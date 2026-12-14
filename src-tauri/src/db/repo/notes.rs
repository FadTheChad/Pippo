use super::{now_ms, required, run, Create};
use crate::db::models::{Book, Note, NotePart, NoteStatus};
use crate::error::{AppError, AppResult};
use toasty::Db;

pub async fn insert_note(db: &Db, note: Create<Note>) -> AppResult<Note> {
    super::transaction(db, async move |tx| {
        let note = note.exec(tx).await?;
        if Book::filter_by_id(&note.book_id)
            .first()
            .exec(tx)
            .await?
            .is_none()
        {
            return Err(AppError::NotFound("book".into()));
        }
        Ok(note)
    })
    .await
}

pub struct NewStudyNote<'a> {
    pub id: &'a str,
    pub book_id: String,
    pub title: &'a str,
    pub part_limit: usize,
    pub instructions: Option<String>,
    pub sections: Vec<String>,
    pub provider: String,
    pub model: &'a str,
}
pub async fn start_note(db: &Db, note: NewStudyNote<'_>) -> AppResult<Note> {
    let now = now_ms();
    insert_note(
        db,
        Note::create()
            .id(note.id)
            .book_id(note.book_id)
            .title(note.title)
            .content("")
            .part_limit(Some(note.part_limit as i64))
            .instructions(note.instructions)
            .section_ids(toasty::Json(note.sections))
            .status(NoteStatus::Generating)
            .model_provider_id(note.provider)
            .model(note.model)
            .created_at(now)
            .updated_at(now),
    )
    .await
}

pub async fn checkpoint(db: &Db, id: &str, position: i64, content: &str) -> AppResult<()> {
    super::transaction(db, async move |tx| {
        require_running(tx, id).await?;
        NotePart::create()
            .id(super::new_id())
            .note_id(id)
            .position(position)
            .content(content)
            .exec(tx)
            .await?;
        Ok(())
    })
    .await
}

async fn require_running(tx: &mut toasty::Transaction<'_>, id: &str) -> AppResult<Note> {
    Note::filter_by_id(id)
        .first()
        .exec(tx)
        .await?
        .filter(|n| n.status == NoteStatus::Generating)
        .ok_or_else(|| AppError::Invalid("Note generation is no longer active.".into()))
}

pub async fn resume_note(db: &Db, id: &str, book: &str) -> AppResult<(Note, usize)> {
    super::transaction(db, async move |tx| {
        let mut note = Note::filter_by_id(id)
            .first()
            .exec(tx)
            .await?
            .filter(|n| {
                n.book_id == book
                    && n.part_limit.is_some()
                    && matches!(n.status, NoteStatus::Failed | NoteStatus::Cancelled)
            })
            .ok_or_else(|| AppError::Invalid("This note cannot be resumed.".into()))?;
        let parts = NotePart::filter(NotePart::fields().note_id().eq(id))
            .order_by(NotePart::fields().position().asc())
            .exec(tx)
            .await?;
        let content = parts.iter().map(|p| p.content.as_str()).collect::<String>();
        note.update()
            .status(NoteStatus::Generating)
            .error(None::<String>)
            .exec(tx)
            .await?;
        note.content = content;
        Ok((note, parts.len()))
    })
    .await
}

pub async fn get_note(db: &Db, id: &str) -> AppResult<Note> {
    required(db, Note::filter_by_id(id).first(), "note").await
}

pub type NoteOutline = (String, String, String, NoteStatus, i64);
pub async fn note_outline(db: &Db, book_id: &str) -> AppResult<Vec<NoteOutline>> {
    let f = Note::fields();
    run(
        db,
        Note::filter_by_book_id(book_id)
            .order_by(f.updated_at().desc())
            .select((f.id(), f.book_id(), f.title(), f.status(), f.updated_at())),
    )
    .await
}

pub async fn find_notes(db: &Db, query: &str) -> AppResult<Vec<NoteOutline>> {
    let query = query.to_lowercase();
    let f = Note::fields();
    let mut offset = 0;
    let mut matches = Vec::new();
    while matches.len() < 25 {
        let rows = run(
            db,
            Note::all()
                .order_by((f.updated_at().desc(), f.id().asc()))
                .limit(64)
                .offset(offset)
                .select((
                    f.id(),
                    f.book_id(),
                    f.title(),
                    f.status(),
                    f.updated_at(),
                    f.content(),
                )),
        )
        .await?;
        let count = rows.len();
        matches.extend(
            rows.into_iter()
                .filter_map(|(id, book, title, status, updated, content)| {
                    (title.to_lowercase().contains(&query)
                        || content.to_lowercase().contains(&query))
                    .then_some((id, book, title, status, updated))
                })
                .take(25 - matches.len()),
        );
        if count < 64 {
            break;
        }
        offset += count;
    }
    Ok(matches)
}

pub async fn update_note_content(
    db: &Db,
    id: &str,
    content: String,
    status: NoteStatus,
    error: Option<String>,
) -> AppResult<()> {
    super::transaction(db, async move |tx| {
        let mut note = require_running(tx, id).await?;
        note.update()
            .content(content)
            .status(status)
            .error(error)
            .updated_at(now_ms())
            .exec(tx)
            .await?;
        if status == NoteStatus::Done {
            NotePart::filter(NotePart::fields().note_id().eq(id))
                .delete()
                .exec(tx)
                .await?;
        }
        Ok(())
    })
    .await
}

pub async fn save_note(db: &Db, id: &str, title: String, content: String) -> AppResult<()> {
    let title = crate::text::clean_title(&title)?;
    super::transaction(db, async move |tx| {
        let mut note = Note::filter_by_id(id)
            .first()
            .exec(tx)
            .await?
            .ok_or_else(|| AppError::NotFound("note".into()))?;
        if note.status == NoteStatus::Generating {
            return Err(AppError::Invalid("Stop generation before editing.".into()));
        }
        NotePart::filter(NotePart::fields().note_id().eq(id))
            .delete()
            .exec(tx)
            .await?;
        note.update()
            .title(title)
            .content(content)
            .status(NoteStatus::Done)
            .error(None::<String>)
            .part_limit(None::<i64>)
            .updated_at(now_ms())
            .exec(tx)
            .await?;
        Ok(())
    })
    .await
}

pub async fn delete_note(db: &Db, id: &str) -> AppResult<()> {
    super::transaction(db, async move |tx| {
        let f = Note::fields();
        if Note::filter(f.id().eq(id).and(f.status().ne(NoteStatus::Generating)))
            .delete()
            .affected_count()
            .exec(tx)
            .await?
            == 0
        {
            return Err(AppError::NotFound("note".into()));
        }
        NotePart::filter(NotePart::fields().note_id().eq(id))
            .delete()
            .exec(tx)
            .await?;
        Ok(())
    })
    .await
}

/// Atomically mark and count the work interrupted by the previous shutdown.
pub async fn fail_interrupted_notes(db: &Db) -> AppResult<u64> {
    Ok(toasty::sql::statement(
        "UPDATE notes SET status = 'failed', error = 'Interrupted when Pippo closed.', \
         content = COALESCE((SELECT group_concat(content, '') FROM (SELECT content FROM note_parts WHERE note_id=notes.id ORDER BY position)), content), \
         updated_at = ?1 WHERE status = 'generating'",
    )
    .bind(now_ms())
    .exec(&mut db.clone())
    .await?)
}
