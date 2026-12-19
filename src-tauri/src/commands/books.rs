//! Library and imported-book commands.

use std::path::{Path, PathBuf};

use serde::Serialize;
use specta::Type;
use tauri::{AppHandle, State};
use toasty::Db;

use crate::books;
use crate::db::models::Book;
use crate::db::repo;
use crate::error::{AppError, AppResult};

#[derive(Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct BookDto {
    pub id: String,
    pub title: String,
    pub author: Option<String>,
    pub file_name: String,
    pub page_count: f64,
    pub section_count: f64,
    pub note_count: f64,
    pub created_at: f64,
    pub updated_at: f64,
}

#[derive(Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SectionDto {
    pub id: String,
    pub parent_id: Option<String>,
    pub position: f64,
    pub depth: f64,
    pub title: String,
    pub start_page: f64,
    pub end_page: f64,
    pub char_count: f64,
}

#[derive(Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct BookDetailDto {
    pub book: BookDto,
    pub sections: Vec<SectionDto>,
    pub pdf_path: String,
    pub pdf_export: bool,
}

impl BookDto {
    fn new(book: Book, section_count: i64, note_count: i64) -> Self {
        Self {
            id: book.id,
            title: book.title,
            author: book.author,
            file_name: book.file_name,
            page_count: book.page_count as f64,
            section_count: section_count as f64,
            note_count: note_count as f64,
            created_at: book.created_at as f64,
            updated_at: book.updated_at as f64,
        }
    }
}

impl From<repo::SectionOutline> for SectionDto {
    fn from(
        (id, parent_id, position, depth, title, start_page, end_page, char_count): repo::SectionOutline,
    ) -> Self {
        Self {
            id,
            parent_id,
            position: position as f64,
            depth: depth as f64,
            title,
            start_page: start_page as f64,
            end_page: end_page as f64,
            char_count: char_count as f64,
        }
    }
}

#[tauri::command]
#[specta::specta]
pub async fn list_books(db: State<'_, Db>) -> AppResult<Vec<BookDto>> {
    let books = repo::list_books(&db).await?;
    let counts = repo::library_counts(&db).await?;
    Ok(books
        .into_iter()
        .map(|book| {
            let (sections, notes) = counts.get(&book.id).copied().unwrap_or_default();
            BookDto::new(book, sections, notes)
        })
        .collect())
}

#[tauri::command]
#[specta::specta]
pub async fn book_note_count(id: String, db: State<'_, Db>) -> AppResult<u32> {
    repo::note_count(&db, &id)
        .await?
        .try_into()
        .map_err(|_| crate::error::AppError::Database("Invalid note count".into()))
}

#[tauri::command]
#[specta::specta]
pub async fn import_book(path: String, app: AppHandle, db: State<'_, Db>) -> AppResult<BookDto> {
    let (book, count) = books::import_pdf(path.into(), crate::app_data_dir(&app)?, &db).await?;
    Ok(BookDto::new(book, count, 0))
}

#[tauri::command]
#[specta::specta]
pub async fn get_book(id: String, app: AppHandle, db: State<'_, Db>) -> AppResult<BookDetailDto> {
    let book = repo::get_book(&db, &id).await?;
    let sections = repo::section_outline(&db, &id).await?;
    let note_count = repo::note_count(&db, &id).await?;
    let pdf_path = books::storage_path(&crate::app_data_dir(&app)?, &id)
        .to_string_lossy()
        .into_owned();
    Ok(BookDetailDto {
        book: BookDto::new(book, sections.len() as i64, note_count as i64),
        sections: sections.into_iter().map(Into::into).collect(),
        pdf_path,
        pdf_export: cfg!(feature = "pdf-export"),
    })
}

#[tauri::command]
#[specta::specta]
pub async fn rename_book(id: String, title: String, db: State<'_, Db>) -> AppResult<String> {
    let title = crate::text::clean_title(&title)?;
    repo::rename_book(&db, &id, title.clone()).await?;
    Ok(title)
}

// Two concurrent deletions must not interpret each other's staged file as a
// missing PDF, or restore it after the other transaction has committed.
static DELETIONS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[tauri::command]
#[specta::specta]
pub async fn delete_book(
    id: String,
    app: AppHandle,
    db: State<'_, Db>,
    registry: State<'_, crate::runs::CancelRegistry>,
) -> AppResult<()> {
    let _guard = DELETIONS.lock().await;
    let path = books::storage_path(&crate::app_data_dir(&app)?, &id);
    repo::get_book(&db, &id).await?;
    let staged = path.with_extension("deleting");
    let moved = match tokio::fs::rename(&path, &staged).await {
        Ok(()) => true,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
        Err(error) => return Err(error.into()),
    };
    if let Err(error) = repo::delete_book(&db, &id).await {
        if moved {
            tokio::fs::rename(staged, path).await?;
        }
        return Err(error);
    }
    registry.cancel_owner(&id);
    if moved {
        let _ = tokio::fs::remove_file(staged).await;
    }
    Ok(())
}

pub async fn recover_book_files(dir: PathBuf, db: &Db) -> AppResult<()> {
    let _imports = books::pause_imports().await?;
    let _deletions = DELETIONS.lock().await;
    let mut files = match tokio::fs::read_dir(dir.join("books")).await {
        Ok(files) => files,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.into()),
    };
    let mut errors = Vec::new();
    while let Some(file) = files.next_entry().await? {
        let path = file.path();
        if let Err(e) = recover_file(&path, db).await {
            errors.push(format!("{}: {e}", path.display()));
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(AppError::Io(errors.join("; ")))
    }
}

async fn recover_file(path: &Path, db: &Db) -> AppResult<()> {
    let importing = match path.extension().and_then(|s| s.to_str()) {
        Some("importing") => true,
        Some("deleting") => false,
        _ => return Ok(()),
    };
    let Some(id) = path.file_stem().and_then(|s| s.to_str()) else {
        return Ok(());
    };
    if !tokio::fs::symlink_metadata(path).await?.is_file() {
        return Err(AppError::Io("Expected a staged file".into()));
    }
    let pdf = path.with_extension("pdf");
    match repo::get_book(db, id).await {
        Ok(_) => {
            if !tokio::fs::try_exists(&pdf).await? {
                tokio::fs::rename(path, pdf).await?;
                return Ok(());
            }
            if !importing {
                return Err(AppError::Io("Cannot restore over an existing PDF".into()));
            }
        }
        Err(AppError::NotFound(_)) => {
            if importing {
                match tokio::fs::remove_file(pdf).await {
                    Ok(()) => {}
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                    Err(e) => return Err(e.into()),
                }
            }
        }
        Err(e) => return Err(e),
    }
    tokio::fs::remove_file(path).await?;
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn touch_book(id: String, db: State<'_, Db>) -> AppResult<()> {
    repo::touch_book(&db, &id).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[tokio::test]
    async fn recovery_continues_after_independent_failures_and_preserves_committed_files() {
        let db = crate::db::open_url("sqlite::memory:").await.unwrap();
        for id in ["live", "committed"] {
            let book = Book::create()
                .id(id)
                .title(id)
                .file_name("book.pdf")
                .page_count(1_i64)
                .created_at(0_i64)
                .updated_at(0_i64);
            repo::insert_book(&db, book, vec![]).await.unwrap();
        }
        let dir = std::env::temp_dir().join(format!("pippo-{}", repo::new_id()));
        let library = dir.join("books");
        fs::create_dir_all(&library).unwrap();
        for name in ["broken.deleting", "blocked.deleting"] {
            fs::create_dir(library.join(name)).unwrap();
        }
        for name in [
            "live.deleting",
            "gone.deleting",
            "partial.importing",
            "unrelated.pdf",
        ] {
            fs::write(library.join(name), name).unwrap();
        }
        for id in ["pending", "committed"] {
            let path = books::storage_path(&dir, id);
            let staged = path.with_extension("importing");
            fs::write(&staged, id).unwrap();
            fs::hard_link(staged, path).unwrap();
        }
        let error = recover_book_files(dir.clone(), &db)
            .await
            .unwrap_err()
            .to_string();
        assert!(error.contains("broken.deleting") && error.contains("blocked.deleting"));
        for name in [
            "live.deleting",
            "gone.deleting",
            "partial.importing",
            "pending.importing",
            "pending.pdf",
            "committed.importing",
        ] {
            assert!(!library.join(name).exists(), "{name}");
        }
        for (name, expected) in [
            ("live.pdf", "live.deleting"),
            ("committed.pdf", "committed"),
            ("unrelated.pdf", "unrelated.pdf"),
        ] {
            assert_eq!(fs::read_to_string(library.join(name)).unwrap(), expected);
        }
        fs::remove_dir_all(dir).unwrap();
    }
}
