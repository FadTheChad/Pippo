//! Study-note CRUD, export (Markdown and PDF), generation and cancellation.

use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{ipc::Channel, State};
use toasty::Db;

use super::providers::{self, ModelRef};
use crate::ai::notes::{self, NoteGeneration};
use crate::ai::provider;
use crate::db::models::{Note, NoteStatus};
use crate::db::repo;
use crate::error::{AppError, AppResult};
#[cfg(feature = "pdf-export")]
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
    pub resumable: bool,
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
            resumable: note.part_limit.is_some()
                && matches!(note.status, NoteStatus::Failed | NoteStatus::Cancelled),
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
    pub resume: bool,
}

#[tauri::command]
#[specta::specta]
pub async fn list_notes(book_id: String, db: State<'_, Db>) -> AppResult<Vec<NoteSummary>> {
    Ok(repo::note_outline(&db, &book_id)
        .await?
        .into_iter()
        .map(Into::into)
        .collect())
}

#[derive(Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct NoteSummary {
    pub id: String,
    pub book_id: String,
    pub title: String,
    pub status: NoteStatus,
    #[specta(type=specta_typescript::Number)]
    pub updated_at: i64,
}
impl From<repo::NoteOutline> for NoteSummary {
    fn from((id, book_id, title, status, updated_at): repo::NoteOutline) -> Self {
        Self {
            id,
            book_id,
            title,
            status,
            updated_at,
        }
    }
}
#[tauri::command]
#[specta::specta]
pub async fn search_notes(query: String, db: State<'_, Db>) -> AppResult<Vec<NoteSummary>> {
    if query.trim().is_empty() {
        return Ok(Vec::new());
    }
    Ok(repo::find_notes(&db, query.trim())
        .await?
        .into_iter()
        .map(Into::into)
        .collect())
}

async fn insert_manual_note(
    db: &Db,
    book_id: String,
    title: &str,
    content: String,
) -> AppResult<NoteSummary> {
    let now = repo::now_ms();
    let note = repo::insert_note(
        db,
        Note::create()
            .id(repo::new_id())
            .book_id(book_id)
            .title(crate::text::clean_title(title)?)
            .content(content)
            .section_ids(toasty::Json(Vec::new()))
            .status(NoteStatus::Done)
            .created_at(now)
            .updated_at(now),
    )
    .await?;
    Ok(NoteSummary {
        id: note.id,
        book_id: note.book_id,
        title: note.title,
        status: note.status,
        updated_at: note.updated_at,
    })
}

#[tauri::command]
#[specta::specta]
pub async fn create_note(
    book_id: String,
    title: String,
    content: String,
    db: State<'_, Db>,
) -> AppResult<NoteSummary> {
    insert_manual_note(&db, book_id, &title, content).await
}

#[tauri::command]
#[specta::specta]
pub async fn get_note(id: String, db: State<'_, Db>) -> AppResult<NoteDto> {
    Ok(repo::get_note(&db, &id).await?.into())
}

/// Retry a failed final write only after the native run has released this book.
/// A successful write whose acknowledgement was lost is returned unchanged.
#[tauri::command]
#[specta::specta]
pub async fn recover_note(
    id: String,
    content: Option<String>,
    db: State<'_, Db>,
    registry: State<'_, CancelRegistry>,
) -> AppResult<NoteDto> {
    recover(&db, &registry, &id, content).await
}

async fn recover(
    db: &Db,
    registry: &CancelRegistry,
    id: &str,
    content: Option<String>,
) -> AppResult<NoteDto> {
    let saved = repo::get_note(db, id).await?;
    if saved.status != NoteStatus::Generating {
        return Ok(saved.into());
    }
    let _guard = registry.register(&repo::new_id(), &saved.book_id)?;
    repo::update_note_content(
        db,
        id,
        content.unwrap_or(saved.content),
        NoteStatus::Failed,
        Some("Generation was interrupted. Check the saved text before continuing.".into()),
    )
    .await?;
    Ok(repo::get_note(db, id).await?.into())
}

#[tauri::command]
#[specta::specta]
pub async fn save_note(
    id: String,
    title: String,
    content: String,
    db: State<'_, Db>,
) -> AppResult<NoteSummary> {
    Ok(repo::save_note(&db, &id, title, content).await?.into())
}

#[tauri::command]
#[specta::specta]
pub async fn delete_note(id: String, db: State<'_, Db>) -> AppResult<()> {
    repo::delete_note(&db, &id).await
}

#[tauri::command]
#[specta::specta]
pub async fn export_note_to_file(
    id: String,
    app: tauri::AppHandle,
    db: State<'_, Db>,
) -> AppResult<Option<String>> {
    let note = repo::get_note(&db, &id).await?;
    let Some(path) = super::export::destination(&app, &note.title, "md").await? else {
        return Ok(None);
    };
    super::export::write(&path, note.content.as_bytes()).await?;
    Ok(Some(path.display().to_string()))
}

#[cfg(feature = "pdf-export")]
async fn note_document(db: &Db, id: &str, details: bool) -> AppResult<NoteDocument> {
    let note = repo::get_note(db, id).await?;
    let mut book_title = String::new();
    let mut sections = Vec::new();
    if details {
        book_title = repo::get_book(db, &note.book_id).await?.title;
        let ids = note.section_ids.0;
        if ids.len() > 3 {
            // The details line only displays a count for a large selection.
            sections.push(format!("{} sections", ids.len()));
        } else if !ids.is_empty() {
            sections = repo::section_outline(db, &note.book_id)
                .await?
                .into_iter()
                .filter(|row| ids.contains(&row.0))
                .map(|row| row.4)
                .collect();
        }
    }
    Ok(NoteDocument {
        title: note.title,
        book_title,
        sections,
        updated_at: note.updated_at,
        markdown: note.content,
    })
}

/// Runs CPU-bound typesetting off the async runtime.
#[cfg(feature = "pdf-export")]
async fn typeset<T: Send + 'static>(
    work: impl FnOnce() -> AppResult<T> + Send + 'static,
) -> AppResult<T> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|e| AppError::Invalid(format!("typesetting stopped: {e}")))?
}

#[cfg(feature = "pdf-export")]
#[tauri::command]
#[specta::specta]
pub async fn preview_note_pdf(
    id: String,
    options: PdfOptions,
    db: State<'_, Db>,
) -> AppResult<PdfPreview> {
    let doc = note_document(&db, &id, options.book_details).await?;
    static PREVIEW: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);
    let permit = PREVIEW
        .acquire()
        .await
        .map_err(|e| AppError::Invalid(e.to_string()))?;
    let result = typeset(move || pdf::preview(&doc, &options)).await;
    drop(permit);
    result
}

#[cfg(feature = "pdf-export")]
#[tauri::command]
#[specta::specta]
pub async fn export_note_pdf(
    id: String,
    options: PdfOptions,
    app: tauri::AppHandle,
    db: State<'_, Db>,
) -> AppResult<Option<String>> {
    let doc = note_document(&db, &id, options.book_details).await?;
    let Some(path) = super::export::destination(&app, &doc.title, "pdf").await? else {
        return Ok(None);
    };
    let bytes = typeset(move || pdf::export(&doc, &options)).await?;
    super::export::write(&path, &bytes).await?;
    Ok(Some(path.display().to_string()))
}

#[cfg(feature = "pdf-export")]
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
    let registration = match registry.register(&request.request_id, &request.book_id) {
        Ok(registration) => registration,
        Err(error) => {
            let _ = channel.send(
                runs::FinalEvent::Error {
                    kind: error.kind().into(),
                    message: error.to_string(),
                }
                .into(),
            );
            return Err(error);
        }
    };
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
        mut section_ids,
        mut instructions,
        resume,
        model,
        ..
    } = request;
    let model = providers::clean_model(model)?;
    let connection = providers::connection(db, secrets, &model.provider_id).await?;
    let mut part_limit = 0;
    if resume {
        let saved = repo::get_note(db, &note_id).await?;
        if saved.model_provider_id.as_ref() != Some(&model.provider_id)
            || saved.model.as_ref() != Some(&model.model)
            || saved.book_id != book_id
        {
            return Err(AppError::Invalid(
                "Resume with the original book and model.".into(),
            ));
        }
        section_ids = saved.section_ids.0;
        instructions = saved.instructions;
        part_limit = saved.part_limit.unwrap_or_default().max(1) as usize;
    }
    let book = repo::get_book(db, &book_id).await?;
    let sections = repo::list_sections(db, &book_id).await?;
    let whole_book = section_ids.is_empty();
    let units = notes::select_units(&sections, &section_ids)?;
    if !resume {
        let headers = 1024
            + book.title.len()
            + units.iter().map(|u| u.title.len()).max().unwrap_or(0)
            + instructions.as_deref().unwrap_or_default().len();
        part_limit =
            (provider::input_budget(connection.kind, &model.model).saturating_sub(headers) / 4)
                .min(notes::PART_MAX_CHARS);
        if part_limit == 0 {
            return Err(AppError::Invalid(
                "Instructions exceed this model’s context. Shorten them or select a larger model."
                    .into(),
            ));
        }
    }
    if units.is_empty() {
        return Err(AppError::Invalid(
            "the book has no sections to summarize".into(),
        ));
    }
    let title = notes::note_title(&units, whole_book, &book.title);
    let (mut content, skip) = if resume {
        let (note, skip) = repo::resume_note(db, &note_id, &book_id).await?;
        (note.content, skip)
    } else {
        repo::start_note(
            db,
            repo::NewStudyNote {
                id: &note_id,
                book_id,
                title: &title,
                part_limit,
                instructions: instructions.clone(),
                sections: section_ids,
                provider: model.provider_id,
                model: &model.model,
            },
        )
        .await?;
        (String::new(), 0)
    };
    let result = async {
        channel
            .send(NoteEvent::Started {
                note_id: note_id.clone(),
                title,
            })
            .map_err(|_| AppError::ChannelClosed)?;
        if !content.is_empty() {
            channel
                .send(NoteEvent::TextDelta {
                    text: content.clone(),
                })
                .map_err(|_| AppError::ChannelClosed)?;
        }
        notes::generate(
            NoteGeneration {
                db,
                note_id: &note_id,
                connection: &connection,
                model: &model.model,
                book_title: &book.title,
                units: &units,
                instructions: instructions.as_deref(),
                part_limit,
                skip,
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
    persisted?;
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn manual_note_needs_only_a_book_and_saves_canonical_title() {
        let db = crate::db::open_url("sqlite::memory:").await.unwrap();
        assert!(
            insert_manual_note(&db, "missing".into(), "Draft", String::new())
                .await
                .is_err()
        );
        repo::insert_book(
            &db,
            crate::db::models::Book::create()
                .id("b")
                .title("Study")
                .file_name("b.pdf")
                .page_count(1)
                .created_at(1)
                .updated_at(1),
            vec![],
        )
        .await
        .unwrap();
        assert!(insert_manual_note(&db, "b".into(), "  ", "unsaved".into())
            .await
            .is_err());
        assert!(repo::note_outline(&db, "b").await.unwrap().is_empty());
        let summary = insert_manual_note(&db, "b".into(), "  First  draft ", "*Original*".into())
            .await
            .unwrap();
        let note: NoteDto = repo::get_note(&db, &summary.id).await.unwrap().into();
        assert!(note.model.is_none() && !note.resumable);
        assert_eq!(note.content, "*Original*");
        assert_eq!(note.title, "First draft");
        let saved = repo::save_note(&db, &note.id, "  My   draft ".into(), "**One**".into())
            .await
            .unwrap();
        assert_eq!(saved.2, "My draft");
        let stored = repo::get_note(&db, &note.id).await.unwrap();
        assert_eq!(stored.content, "**One**");
        #[cfg(feature = "pdf-export")]
        {
            let doc = note_document(&db, &note.id, true).await.unwrap();
            assert_eq!(doc.title, saved.2);
            assert_eq!(doc.book_title, "Study");
            assert_eq!(doc.markdown, "**One**");
            assert!(note_document(&db, &note.id, false)
                .await
                .unwrap()
                .book_title
                .is_empty());
        }
    }

    #[tokio::test]
    async fn recovery_cannot_overwrite_active_or_already_finished_notes() {
        let db = crate::db::open_url("sqlite::memory:").await.unwrap();
        repo::insert_book(
            &db,
            crate::db::models::Book::create()
                .id("b")
                .title("Study")
                .file_name("b.pdf")
                .page_count(1)
                .created_at(1)
                .updated_at(1),
            vec![],
        )
        .await
        .unwrap();
        repo::start_note(
            &db,
            repo::NewStudyNote {
                id: "note",
                book_id: "b".into(),
                title: "Notes",
                part_limit: 100,
                instructions: None,
                sections: vec![],
                provider: "p".into(),
                model: "m",
            },
        )
        .await
        .unwrap();
        let registry = CancelRegistry::default();
        let run = registry.register("r", "b").unwrap();
        assert!(recover(&db, &registry, "note", Some("early".into()))
            .await
            .is_err());
        drop(run);
        let recovered = recover(&db, &registry, "note", Some("partial".into()))
            .await
            .unwrap();
        assert!(recovered.resumable);
        assert_eq!(recovered.status, NoteStatus::Failed);
        assert_eq!(recovered.content, "partial");
        repo::save_note(&db, "note", "Edited".into(), "saved".into())
            .await
            .unwrap();
        let saved = recover(&db, &registry, "note", Some("stale".into()))
            .await
            .unwrap();
        assert_eq!(saved.content, "saved");
    }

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
