//! Study-note CRUD, export (Markdown and PDF), generation and cancellation.

use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{ipc::Channel, State};
use toasty::Db;

use super::providers::{self, ModelRef};
use crate::ai::notes::{self, NoteGeneration};
use crate::db::models::{Note, NoteStatus};
use crate::db::repo;
use crate::error::{AppError, AppResult};
use crate::pdf::{self, NoteDocument, PdfOptions, PdfPreview, PdfThemeInfo};
use crate::runs::{self, CancelFlag, CancelRegistry, Completion, NoteEvent};
use crate::secrets::Secrets;

#[derive(Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct NoteDto {
    pub id: String,
    pub book_id: String,
    pub title: String,
    pub content: String,
    pub section_ids: Vec<String>,
    pub status: NoteStatus,
    pub error: Option<String>,
    pub model: Option<ModelRef>,
    /// Unix milliseconds.
    pub created_at: f64,
    /// Unix milliseconds.
    pub updated_at: f64,
}

impl From<Note> for NoteDto {
    fn from(note: Note) -> Self {
        Self {
            id: note.id,
            book_id: note.book_id,
            title: note.title,
            content: note.content,
            section_ids: note.section_ids.0,
            status: note.status,
            error: note.error,
            model: ModelRef::from_columns(note.model_provider_id, note.model),
            created_at: note.created_at as f64,
            updated_at: note.updated_at as f64,
        }
    }
}

#[derive(Debug, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct GenerateNote {
    pub request_id: String,
    /// Chosen by the frontend so its live job matches the database row.
    pub note_id: String,
    pub book_id: String,
    /// Empty selects every depth-0 section and its children.
    pub section_ids: Vec<String>,
    pub instructions: Option<String>,
    pub model: ModelRef,
}

#[tauri::command]
#[specta::specta]
pub async fn list_notes(book_id: String, db: State<'_, Db>) -> AppResult<Vec<NoteDto>> {
    Ok(repo::list_notes(&db, &book_id)
        .await?
        .into_iter()
        .map(Into::into)
        .collect())
}

#[tauri::command]
#[specta::specta]
pub async fn save_note(
    id: String,
    title: String,
    content: String,
    db: State<'_, Db>,
) -> AppResult<()> {
    repo::save_note(&db, &id, title, content).await
}

#[tauri::command]
#[specta::specta]
pub async fn delete_note(id: String, db: State<'_, Db>) -> AppResult<()> {
    repo::delete_note(&db, &id).await
}

#[tauri::command]
#[specta::specta]
pub async fn export_note_to_file(id: String, path: String, db: State<'_, Db>) -> AppResult<()> {
    let note = repo::get_note(&db, &id).await?;
    tokio::fs::write(path, note.content).await?;
    Ok(())
}

async fn note_document(db: &Db, id: &str) -> AppResult<NoteDocument> {
    let note = repo::get_note(db, id).await?;
    let book = repo::get_book(db, &note.book_id).await?;
    let sections = if note.section_ids.0.is_empty() {
        Vec::new()
    } else {
        let mut titles = Vec::with_capacity(note.section_ids.0.len());
        for section_id in &note.section_ids.0 {
            titles.push(repo::get_section(db, section_id).await?.title);
        }
        titles
    };
    Ok(NoteDocument {
        title: note.title,
        book_title: book.title,
        sections,
        updated_at: note.updated_at,
        markdown: note.content,
    })
}

/// Runs CPU-bound typesetting off the async runtime.
async fn typeset<T: Send + 'static>(
    work: impl FnOnce() -> AppResult<T> + Send + 'static,
) -> AppResult<T> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|e| AppError::Invalid(format!("typesetting stopped: {e}")))?
}

#[tauri::command]
#[specta::specta]
pub async fn preview_note_pdf(
    id: String,
    options: PdfOptions,
    db: State<'_, Db>,
) -> AppResult<PdfPreview> {
    let doc = note_document(&db, &id).await?;
    let warm = doc.clone();
    let preview = typeset(move || pdf::preview(&doc, &options)).await?;
    // Not awaited: the next switch the reader flips is likely one of these.
    tokio::task::spawn_blocking(move || pdf::prewarm(&warm, &options));
    Ok(preview)
}

#[tauri::command]
#[specta::specta]
pub async fn export_note_pdf(
    id: String,
    options: PdfOptions,
    path: String,
    db: State<'_, Db>,
) -> AppResult<()> {
    let doc = note_document(&db, &id).await?;
    let bytes = typeset(move || pdf::export(&doc, &options)).await?;
    tokio::fs::write(path, bytes).await?;
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn note_pdf_themes() -> AppResult<Vec<PdfThemeInfo>> {
    typeset(pdf::themes).await
}

/// Creates the row, streams its Markdown and retains partial output on stop/error.
#[tauri::command]
#[specta::specta]
pub async fn generate_note(
    request: GenerateNote,
    channel: Channel<NoteEvent>,
    db: State<'_, Db>,
    secrets: State<'_, Secrets>,
    registry: State<'_, CancelRegistry>,
) -> AppResult<()> {
    let registration = registry.register(&request.request_id);
    runs::execute(registration, &channel, |cancel| {
        run(request, &channel, &db, &secrets, cancel)
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub fn cancel_note(request_id: String, registry: State<'_, CancelRegistry>) {
    registry.cancel(&request_id);
}

async fn run(
    request: GenerateNote,
    channel: &Channel<NoteEvent>,
    db: &Db,
    secrets: &Secrets,
    cancel: CancelFlag,
) -> AppResult<Completion> {
    let GenerateNote {
        note_id,
        book_id,
        section_ids,
        instructions,
        model,
        ..
    } = request;
    let model = providers::clean_model(model)?;
    let connection = providers::connection(db, secrets, &model.provider_id).await?;
    let book = repo::get_book(db, &book_id).await?;
    let sections = repo::list_sections(db, &book_id).await?;
    let whole_book = section_ids.is_empty();
    let units = notes::select_units(&sections, &section_ids)?;
    if units.is_empty() {
        return Err(AppError::Invalid(
            "the book has no sections to summarize".into(),
        ));
    }
    let title = notes::note_title(&units, whole_book, &book.title);
    let now = repo::now_ms();
    repo::insert_note(
        db,
        Note::create()
            .id(&note_id)
            .book_id(book_id)
            .title(&title)
            .content("")
            .section_ids(toasty::Json(section_ids))
            .status(NoteStatus::Generating)
            .model_provider_id(model.provider_id)
            .model(&model.model)
            .created_at(now)
            .updated_at(now),
    )
    .await?;

    let mut content = String::new();
    let result = async {
        channel
            .send(NoteEvent::Started {
                note_id: note_id.clone(),
                title,
            })
            .map_err(|_| AppError::ChannelClosed)?;
        notes::generate(
            NoteGeneration {
                db,
                note_id: &note_id,
                connection: &connection,
                model: &model.model,
                book_title: &book.title,
                units: &units,
                instructions: instructions.as_deref(),
            },
            &cancel,
            channel,
            &mut content,
        )
        .await
    }
    .await;

    let (status, error) = match &result {
        Err(error) => (NoteStatus::Failed, Some(error.to_string())),
        Ok(Completion::Cancelled) => (NoteStatus::Cancelled, None),
        Ok(Completion::Done) => (NoteStatus::Done, None),
    };
    let persisted = repo::update_note_content(db, &note_id, content, status, error).await;
    let completion = result?;
    persisted?;
    Ok(completion)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn note_status_uses_the_stored_wire_names() {
        for (stored, status) in [
            ("generating", NoteStatus::Generating),
            ("done", NoteStatus::Done),
            ("cancelled", NoteStatus::Cancelled),
            ("failed", NoteStatus::Failed),
        ] {
            assert_eq!(
                serde_json::to_value(status).unwrap(),
                serde_json::Value::String(stored.into())
            );
        }
    }
}
