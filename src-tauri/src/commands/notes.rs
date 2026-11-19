//! Study-note CRUD, export, generation and cancellation.

use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{ipc::Channel, State};
use toasty::Db;

use super::dto::ModelRef;
use super::providers;
use crate::ai::cancel::{CancelFlag, CancelRegistry};
use crate::ai::notes::{self, NoteEvent};
use crate::db::models::Note;
use crate::db::repo;
use crate::error::{AppError, AppResult};
use crate::secrets::Secrets;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum NoteStatus {
    Generating,
    Done,
    Cancelled,
    Failed,
}

impl NoteStatus {
    fn parse(status: &str) -> AppResult<Self> {
        match status {
            "generating" => Ok(Self::Generating),
            "done" => Ok(Self::Done),
            "cancelled" => Ok(Self::Cancelled),
            "failed" => Ok(Self::Failed),
            _ => Err(AppError::Database(format!(
                "unknown note status `{status}`"
            ))),
        }
    }
}

#[derive(Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct NoteDto {
    pub id: String,
    pub book_id: String,
    pub title: String,
    pub content: String,
    pub section_ids: Vec<String>,
    pub status: NoteStatus,
    pub model: Option<ModelRef>,
    /// Unix milliseconds.
    pub created_at: f64,
    /// Unix milliseconds.
    pub updated_at: f64,
}

impl TryFrom<Note> for NoteDto {
    type Error = AppError;

    fn try_from(note: Note) -> AppResult<Self> {
        let section_ids = serde_json::from_str(&note.section_ids).map_err(|e| {
            AppError::Database(format!("invalid section ids in note {}: {e}", note.id))
        })?;
        Ok(Self {
            id: note.id,
            book_id: note.book_id,
            title: note.title,
            content: note.content,
            section_ids,
            status: NoteStatus::parse(&note.status)?,
            model: note
                .model_provider_id
                .zip(note.model)
                .map(|(provider_id, model)| ModelRef { provider_id, model }),
            created_at: note.created_at as f64,
            updated_at: note.updated_at as f64,
        })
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
    repo::notes_for_book(&db, &book_id)
        .await?
        .into_iter()
        .map(NoteDto::try_from)
        .collect()
}

#[tauri::command]
#[specta::specta]
pub async fn get_note(id: String, db: State<'_, Db>) -> AppResult<NoteDto> {
    NoteDto::try_from(repo::get_note(&db, &id).await?)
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
    tokio::fs::write(path, note.content)
        .await
        .map_err(|e| AppError::Invalid(format!("could not write file: {e}")))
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
    let run_guard = registry.register(&request.request_id);
    let result = run(request, &channel, &db, &secrets, &run_guard.flag).await;
    let cancelled = run_guard.flag.is_cancelled();
    drop(run_guard);

    let event = match &result {
        Ok(()) if cancelled => NoteEvent::Cancelled,
        Ok(()) => NoteEvent::Done,
        Err(err) => NoteEvent::Error {
            kind: err.kind().to_string(),
            message: err.to_string(),
        },
    };
    let _ = channel.send(event);
    result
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
    cancel: &CancelFlag,
) -> AppResult<()> {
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
    let sections = repo::book_sections(db, &book_id).await?;
    let whole_book = section_ids.is_empty();
    let units = notes::select_units(&sections, &section_ids)?;
    if units.is_empty() {
        return Err(AppError::Invalid(
            "the book has no sections to summarize".into(),
        ));
    }
    let title = notes::note_title(&units, whole_book, &book.title);
    let now = repo::now_ms();
    let stored_section_ids = serde_json::to_string(&section_ids)
        .map_err(|e| AppError::Database(format!("could not store section ids: {e}")))?;
    repo::insert_note(
        db,
        Note {
            id: note_id.clone(),
            book_id,
            title: title.clone(),
            content: String::new(),
            section_ids: stored_section_ids,
            status: "generating".into(),
            model_provider_id: Some(model.provider_id),
            model: Some(model.model.clone()),
            created_at: now,
            updated_at: now,
        },
    )
    .await?;

    let _ = channel.send(NoteEvent::Started {
        note_id: note_id.clone(),
        title,
    });
    let mut content = String::new();
    let result = notes::generate(
        db,
        &note_id,
        &connection,
        &model.model,
        &book.title,
        &units,
        instructions.as_deref(),
        cancel,
        channel,
        &mut content,
    )
    .await;

    let status = if result.is_err() {
        "failed"
    } else if cancel.is_cancelled() {
        "cancelled"
    } else {
        "done"
    };
    let persisted = repo::update_note_content(db, &note_id, content, status).await;
    match result {
        Err(error) => {
            let _ = persisted;
            Err(error)
        }
        Ok(()) => persisted,
    }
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
            assert_eq!(NoteStatus::parse(stored).unwrap(), status);
            assert_eq!(
                serde_json::to_value(status).unwrap(),
                serde_json::Value::String(stored.into())
            );
        }
        assert!(NoteStatus::parse("unknown").is_err());
    }
}
