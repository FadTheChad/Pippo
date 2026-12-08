use super::{now_ms, required, run, Create};
use crate::db::models::{Note, NoteStatus};
use crate::error::{AppError, AppResult};
use toasty::Db;

pub async fn insert_note(db: &Db, note: Create<Note>) -> AppResult<Note> {
    run(db, note).await
}

pub async fn get_note(db: &Db, id: &str) -> AppResult<Note> {
    required(db, Note::filter_by_id(id).first(), "note").await
}

pub async fn list_notes(db: &Db, book_id: &str) -> AppResult<Vec<Note>> {
    run(
        db,
        Note::filter_by_book_id(book_id).order_by(Note::fields().updated_at().desc()),
    )
    .await
}

pub async fn update_note_content(
    db: &Db,
    id: &str,
    content: String,
    status: NoteStatus,
    error: Option<String>,
) -> AppResult<()> {
    let mut note = get_note(db, id).await?;
    note.update()
        .content(content)
        .status(status)
        .error(error)
        .updated_at(now_ms())
        .exec(&mut db.clone())
        .await?;
    Ok(())
}

pub async fn save_note(db: &Db, id: &str, title: String, content: String) -> AppResult<()> {
    let mut note = get_note(db, id).await?;
    note.update()
        .title(title)
        .content(content)
        .updated_at(now_ms())
        .exec(&mut db.clone())
        .await?;
    Ok(())
}

pub async fn delete_note(db: &Db, id: &str) -> AppResult<()> {
    if run(db, Note::filter_by_id(id).delete().affected_count()).await? == 0 {
        return Err(AppError::NotFound("note".into()));
    }
    Ok(())
}

/// Atomically mark and count the work interrupted by the previous shutdown.
pub async fn fail_interrupted_notes(db: &Db) -> AppResult<u64> {
    Ok(toasty::sql::statement(
        "UPDATE notes SET status = 'failed', error = 'Interrupted when Pippo closed.', \
         updated_at = ?1 WHERE status = 'generating'",
    )
    .bind(now_ms())
    .exec(&mut db.clone())
    .await?)
}
