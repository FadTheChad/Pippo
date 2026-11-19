//! Library and imported-book commands.

use serde::Serialize;
use specta::Type;
use tauri::{AppHandle, Manager, State};
use toasty::Db;

use crate::books;
use crate::db::models::{Book, BookSection};
use crate::db::repo;
use crate::error::{AppError, AppResult};

const TITLE_MAX_CHARS: usize = 200;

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

impl From<BookSection> for SectionDto {
    fn from(section: BookSection) -> Self {
        Self {
            id: section.id,
            parent_id: section.parent_id,
            position: section.position as f64,
            depth: section.depth as f64,
            title: section.title,
            start_page: section.start_page as f64,
            end_page: section.end_page as f64,
            char_count: section.char_count as f64,
        }
    }
}

#[tauri::command]
#[specta::specta]
pub async fn list_books(db: State<'_, Db>) -> AppResult<Vec<BookDto>> {
    let books = repo::all_books(&db).await?;
    let mut result = Vec::with_capacity(books.len());
    for book in books {
        let (sections, notes) = repo::book_counts(&db, &book.id).await?;
        result.push(BookDto::new(book, sections, notes));
    }
    Ok(result)
}

#[tauri::command]
#[specta::specta]
pub async fn import_book(path: String, app: AppHandle, db: State<'_, Db>) -> AppResult<BookDto> {
    let source = std::path::PathBuf::from(path);
    let id = repo::new_id();
    let (book, sections) = books::load_pdf(source.clone(), id.clone()).await?;
    let app_data = app
        .path()
        .app_data_dir()
        .map_err(|e| AppError::Invalid(e.to_string()))?;
    let destination = books::storage_path(&app_data, &id);
    if let Some(parent) = destination.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|e| AppError::Invalid(format!("could not create book storage: {e}")))?;
    }
    tokio::fs::copy(&source, &destination)
        .await
        .map_err(|e| AppError::Invalid(format!("could not copy PDF: {e}")))?;
    let dto = BookDto::new(book.clone(), sections.len() as i64, 0);
    if let Err(error) = repo::insert_book(&db, book, sections).await {
        let _ = tokio::fs::remove_file(destination).await;
        return Err(error);
    }
    Ok(dto)
}

#[tauri::command]
#[specta::specta]
pub async fn get_book(id: String, app: AppHandle, db: State<'_, Db>) -> AppResult<BookDetailDto> {
    let book = repo::get_book(&db, &id).await?;
    let sections = repo::book_sections(&db, &id).await?;
    let (section_count, note_count) = repo::book_counts(&db, &id).await?;
    let app_data = app
        .path()
        .app_data_dir()
        .map_err(|e| AppError::Invalid(e.to_string()))?;
    let pdf_path = books::storage_path(&app_data, &id)
        .to_string_lossy()
        .into_owned();
    Ok(BookDetailDto {
        book: BookDto::new(book, section_count, note_count),
        sections: sections.into_iter().map(Into::into).collect(),
        pdf_path,
    })
}

#[tauri::command]
#[specta::specta]
pub async fn get_section_text(section_id: String, db: State<'_, Db>) -> AppResult<String> {
    Ok(repo::get_section(&db, &section_id).await?.text)
}

#[tauri::command]
#[specta::specta]
pub async fn rename_book(id: String, title: String, db: State<'_, Db>) -> AppResult<()> {
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    if title.is_empty() {
        return Err(AppError::Invalid("title cannot be empty".into()));
    }
    let title = title.chars().take(TITLE_MAX_CHARS).collect();
    repo::rename_book(&db, &id, title).await
}

#[tauri::command]
#[specta::specta]
pub async fn delete_book(id: String, app: AppHandle, db: State<'_, Db>) -> AppResult<()> {
    repo::delete_book(&db, &id).await?;
    let app_data = app
        .path()
        .app_data_dir()
        .map_err(|e| AppError::Invalid(e.to_string()))?;
    match tokio::fs::remove_file(books::storage_path(&app_data, &id)).await {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(AppError::Invalid(format!(
            "could not delete stored PDF: {error}"
        ))),
    }
}

#[tauri::command]
#[specta::specta]
pub async fn touch_book(id: String, db: State<'_, Db>) -> AppResult<()> {
    repo::touch_book(&db, &id).await
}
