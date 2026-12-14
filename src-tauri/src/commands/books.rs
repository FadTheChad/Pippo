//! Library and imported-book commands.

use serde::Serialize;
use specta::Type;
use tauri::{AppHandle, State};
use toasty::Db;

use crate::books;
use crate::db::models::Book;
use crate::db::repo;
use crate::error::AppResult;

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
    let source = std::path::PathBuf::from(path);
    let id = repo::new_id();
    let (book, sections) = books::load_pdf(source.clone(), id.clone()).await?;
    let destination = books::storage_path(&crate::app_data_dir(&app)?, &id);
    if let Some(parent) = destination.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    tokio::fs::copy(&source, &destination).await?;
    let section_count = sections.len() as i64;
    match repo::insert_book(&db, book, sections).await {
        Ok(book) => Ok(BookDto::new(book, section_count, 0)),
        Err(error) => {
            let _ = tokio::fs::remove_file(destination).await;
            Err(error)
        }
    }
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
    })
}

#[tauri::command]
#[specta::specta]
pub async fn rename_book(id: String, title: String, db: State<'_, Db>) -> AppResult<()> {
    repo::rename_book(&db, &id, crate::text::clean_title(&title)?).await
}

#[tauri::command]
#[specta::specta]
pub async fn delete_book(
    id: String,
    app: AppHandle,
    db: State<'_, Db>,
    registry: State<'_, crate::runs::CancelRegistry>,
) -> AppResult<()> {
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

pub async fn recover_deletions(dir: std::path::PathBuf, db: &Db) -> AppResult<()> {
    let mut files = match tokio::fs::read_dir(dir.join("books")).await {
        Ok(files) => files,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.into()),
    };
    while let Some(file) = files.next_entry().await? {
        let path = file.path();
        if path.extension().is_none_or(|ext| ext != "deleting") {
            continue;
        }
        let Some(id) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        match repo::get_book(db, id).await {
            Ok(_) => tokio::fs::rename(&path, path.with_extension("pdf")).await?,
            Err(crate::error::AppError::NotFound(_)) => tokio::fs::remove_file(path).await?,
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn touch_book(id: String, db: State<'_, Db>) -> AppResult<()> {
    repo::touch_book(&db, &id).await
}
