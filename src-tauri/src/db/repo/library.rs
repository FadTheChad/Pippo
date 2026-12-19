use super::{conversations::search_pattern, now_ms, required, run, Create};
use crate::db::models::{Book, BookSection, Note};
use crate::error::AppResult;
use std::collections::{BTreeSet, HashMap};
use toasty::{schema::Load, Db};

pub async fn list_books(db: &Db) -> AppResult<Vec<Book>> {
    run(db, Book::all().order_by(Book::fields().updated_at().desc())).await
}

pub async fn has_books(db: &Db) -> AppResult<bool> {
    Ok(run(db, Book::all().count()).await? != 0)
}

pub async fn get_book(db: &Db, id: &str) -> AppResult<Book> {
    required(db, Book::filter_by_id(id).first(), "book").await
}

/// Count using the book_id indexes; never fetch section text or note bodies.
pub async fn library_counts(db: &Db) -> AppResult<HashMap<String, (i64, i64)>> {
    let rows = toasty::sql::query(
        "SELECT b.id,
          (SELECT COUNT(*) FROM book_sections s WHERE s.book_id = b.id),
          (SELECT COUNT(*) FROM notes n WHERE n.book_id = b.id)
        FROM books b",
    )
    .exec(&mut db.clone())
    .await?;
    rows.into_iter()
        .map(|row| {
            let (id, sections, notes) = <(String, i64, i64)>::load(row)?;
            Ok((id, (sections, notes)))
        })
        .collect()
}

pub async fn note_count(db: &Db, book_id: &str) -> AppResult<u64> {
    run(db, Note::filter_by_book_id(book_id).count()).await
}

pub async fn list_sections(db: &Db, book_id: &str) -> AppResult<Vec<BookSection>> {
    run(
        db,
        BookSection::filter_by_book_id(book_id).order_by(BookSection::fields().position().asc()),
    )
    .await
}

/// Reading outline without duplicating PDF text in the IPC detail query.
pub type SectionOutline = (String, Option<String>, i64, i64, String, i64, i64, i64);
pub async fn section_outline(db: &Db, book_id: &str) -> AppResult<Vec<SectionOutline>> {
    let f = BookSection::fields();
    run(
        db,
        BookSection::filter_by_book_id(book_id)
            .order_by(f.position().asc())
            .select((
                f.id(),
                f.parent_id(),
                f.position(),
                f.depth(),
                f.title(),
                f.start_page(),
                f.end_page(),
                f.char_count(),
            )),
    )
    .await
}

pub async fn get_section(db: &Db, id: &str) -> AppResult<BookSection> {
    required(db, BookSection::filter_by_id(id).first(), "section").await
}

pub async fn child_sections(db: &Db, book: &str, parent: &str) -> AppResult<Vec<BookSection>> {
    let f = BookSection::fields();
    run(
        db,
        BookSection::filter(
            f.book_id()
                .eq(book)
                .and(f.parent_id().eq(Some(parent.to_owned()))),
        )
        .order_by(f.position().asc()),
    )
    .await
}

/// Commit metadata and all extracted sections together, returning the persisted book.
pub async fn insert_book(
    db: &Db,
    book: Create<Book>,
    sections: Vec<Create<BookSection>>,
) -> AppResult<Book> {
    super::transaction(db, async move |tx| {
        let book = book.exec(tx).await?;
        for section in sections {
            section.exec(tx).await?;
        }
        Ok(book)
    })
    .await
}

pub async fn rename_book(db: &Db, id: &str, title: String) -> AppResult<()> {
    let mut book = get_book(db, id).await?;
    book.update()
        .title(title)
        .updated_at(now_ms())
        .exec(&mut db.clone())
        .await?;
    Ok(())
}

pub async fn touch_book(db: &Db, id: &str) -> AppResult<()> {
    let mut book = get_book(db, id).await?;
    book.update()
        .updated_at(now_ms())
        .exec(&mut db.clone())
        .await?;
    Ok(())
}

/// Deletes a book, its sections and its notes atomically.
pub async fn delete_book(db: &Db, id: &str) -> AppResult<()> {
    get_book(db, id).await?;
    super::transaction(db, async move |tx| {
        toasty::sql::statement(
            "DELETE FROM note_parts WHERE note_id IN (SELECT id FROM notes WHERE book_id=?)",
        )
        .bind(id.to_owned())
        .exec(tx)
        .await?;
        Note::filter_by_book_id(id).delete().exec(tx).await?;
        BookSection::filter_by_book_id(id).delete().exec(tx).await?;
        Book::filter_by_id(id).delete().exec(tx).await?;
        Ok(())
    })
    .await
}

pub async fn search_sections(
    db: &Db,
    query: &str,
    book_id: Option<&str>,
    limit: usize,
) -> AppResult<Vec<BookSection>> {
    if limit == 0 {
        return Ok(Vec::new());
    }
    let f = BookSection::fields();
    if let Some(pattern) = search_pattern(query) {
        let mut predicate = f.text().like_with_escape(pattern, '\\');
        if let Some(id) = book_id {
            predicate = predicate.and(f.book_id().eq(id));
        }
        return run(
            db,
            BookSection::filter(predicate)
                .order_by((f.position().asc(), f.id().asc()))
                .limit(limit.min(i64::MAX as usize)),
        )
        .await;
    }

    // Position isn't indexed. Seek once through the table (or the book_id
    // index) by rowid and retain only the first `limit` keys in reading order.
    const PAGE: usize = 64;
    let folded = query.to_lowercase();
    let mut best = BTreeSet::new();
    let mut after = 0_i64;
    loop {
        let scan = match book_id {
            Some(id) => toasty::sql::query(
                "SELECT rowid, position, id, text FROM book_sections
                 WHERE rowid > ?1 AND book_id = ?3 ORDER BY rowid LIMIT ?2",
            )
            .bind(after)
            .bind(PAGE as i64)
            .bind(id.to_owned()),
            None => toasty::sql::query(
                "SELECT rowid, position, id, text FROM book_sections
                 WHERE rowid > ?1 ORDER BY rowid LIMIT ?2",
            )
            .bind(after)
            .bind(PAGE as i64),
        };
        let rows = scan.exec(&mut db.clone()).await?;
        let count = rows.len();
        for row in rows {
            let (cursor, position, id, text) = <(i64, i64, String, String)>::load(row)?;
            after = cursor;
            let key = (position, id);
            if best.len() == limit && best.last().is_some_and(|last| last <= &key) {
                continue;
            }
            if text.to_lowercase().contains(&folded) {
                best.insert(key);
                if best.len() > limit {
                    best.pop_last();
                }
            }
        }
        if count < PAGE {
            break;
        }
    }

    // Load page maps and metadata only for results, in bounded IN lists.
    let mut matches = Vec::with_capacity(best.len());
    let mut keys = best.into_iter().map(|(_, id)| id);
    while keys.len() > 0 {
        let ids: Vec<_> = keys.by_ref().take(PAGE).collect();
        let mut predicate = f.id().in_list(ids);
        if let Some(id) = book_id {
            predicate = predicate.and(f.book_id().eq(id));
        }
        matches.extend(
            run(
                db,
                BookSection::filter(predicate).order_by((f.position().asc(), f.id().asc())),
            )
            .await?,
        );
    }
    Ok(matches)
}
