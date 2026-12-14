//! PDF import: parsing, metadata, cleanup and deterministic section splitting.

pub mod clean;
mod extract;
pub mod split;

use std::path::{Path, PathBuf};

use lopdf::{Document, Object};

use crate::db::models::{Book, BookSection};
use crate::db::repo;
use crate::error::{AppError, AppResult};

pub type BookImport = (repo::Create<Book>, Vec<repo::Create<BookSection>>);

/// Parse off the async executor and prepare the atomic library insert.
pub async fn load_pdf(path: PathBuf, book_id: String) -> AppResult<BookImport> {
    static IMPORTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
    let _permit = IMPORTS
        .acquire()
        .await
        .map_err(|e| AppError::Io(e.to_string()))?;
    tokio::task::spawn_blocking(move || load_sync(&path, book_id))
        .await
        .map_err(|e| AppError::Invalid(format!("could not parse PDF: {e}")))?
}

fn load_sync(path: &Path, book_id: String) -> AppResult<BookImport> {
    let document = Document::load(path).map_err(|error| match error {
        lopdf::Error::IO(error) => AppError::from(error),
        other => AppError::Invalid(format!("could not parse PDF: {other}")),
    })?;
    let page_ids = document.get_pages();
    let page_count = page_ids.len();
    let mut raw_pages = Vec::with_capacity(page_count);
    for (page, id) in page_ids {
        let text = extract::page(&document, id)
            .map_err(|e| AppError::Invalid(format!("could not extract page {page}: {e}")))?;
        raw_pages.push(text);
    }
    let pages = clean::clean_pages(&raw_pages);
    if !pages.iter().any(|page| !page.trim().is_empty()) {
        return Err(AppError::Invalid(
            "This PDF has no text layer. Scanned books aren't supported yet.".into(),
        ));
    }

    let outline = document
        .get_toc()
        .map(|toc| {
            toc.toc
                .into_iter()
                .map(|entry| (entry.title, entry.level, entry.page))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let drafts = split::split(&pages, &outline);
    let section_ids: Vec<String> = drafts.iter().map(|_| repo::new_id()).collect();
    let sections = drafts
        .into_iter()
        .enumerate()
        .map(|(index, draft)| {
            BookSection::create()
                .id(&section_ids[index])
                .book_id(&book_id)
                .parent_id(draft.parent.map(|parent| section_ids[parent].clone()))
                .position(index as i64)
                .depth(draft.depth)
                .title(draft.title)
                .start_page(draft.start_page)
                .end_page(draft.end_page)
                .char_count(draft.text.chars().count() as i64)
                .text(draft.text)
                .page_starts(Some(toasty::Json(draft.page_starts)))
        })
        .collect();
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "book.pdf".into());
    let fallback = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Untitled".into());
    let title = metadata_field(&document, b"Title")
        .and_then(clean_metadata)
        .filter(|title| !junk_title(title))
        .unwrap_or(fallback);
    let author = metadata_field(&document, b"Author").and_then(clean_metadata);
    let now = repo::now_ms();
    Ok((
        Book::create()
            .id(book_id)
            .title(title)
            .author(author)
            .file_name(file_name)
            .page_count(page_count as i64)
            .created_at(now)
            .updated_at(now),
        sections,
    ))
}

fn metadata_field(document: &Document, key: &[u8]) -> Option<String> {
    let info = document.trailer.get(b"Info").ok()?;
    let dictionary = match info {
        Object::Dictionary(dictionary) => dictionary,
        Object::Reference(id) => document.get_dictionary(*id).ok()?,
        _ => return None,
    };
    lopdf::decode_text_string(dictionary.get(key).ok()?).ok()
}

fn clean_metadata(value: String) -> Option<String> {
    let value = crate::text::collapse_whitespace(&value);
    (!value.is_empty()).then(|| value.chars().take(300).collect())
}

fn junk_title(title: &str) -> bool {
    title.eq_ignore_ascii_case("untitled") || !title.chars().any(char::is_alphanumeric)
}

/// Books are stored by id so importing never overwrites another library file.
pub fn storage_path(app_data: &Path, book_id: &str) -> PathBuf {
    app_data.join("books").join(format!("{book_id}.pdf"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::content::{Content, Operation};
    use lopdf::{dictionary, Stream};

    #[test]
    fn missing_pdf_is_an_io_error() {
        let missing = std::env::temp_dir().join(format!("pippo-{}.pdf", repo::new_id()));
        assert!(matches!(
            load_sync(&missing, "missing".into()),
            Err(AppError::Io(_))
        ));
    }

    /// Writes a real PDF and parses it back: extraction, cleanup and the
    /// heading-based split all run on actual PDF data, not fixtures of text.
    #[tokio::test]
    async fn round_trips_a_generated_pdf() {
        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let font_id = doc.add_object(dictionary! {
            "Type" => "Font",
            "Subtype" => "Type1",
            "BaseFont" => "Helvetica",
        });
        let resources_id = doc.add_object(dictionary! {
            "Font" => dictionary! { "F1" => font_id },
        });
        let body = "The quick brown fox jumps over the lazy dog near the river bank. ";
        let markers = [
            "alpha", "beta", "gamma", "delta", "epsilon", "zeta", "eta", "theta",
        ];
        let mut page_ids = Vec::new();
        for page in 1..=8 {
            // Chapter headings on 2 of 8 pages stay below the header threshold.
            let heading = match page {
                1 => Some("Chapter 1".to_string()),
                5 => Some("Chapter 2".to_string()),
                _ => None,
            };
            let lines: Vec<String> = heading
                .into_iter()
                .chain([format!(
                    "Page {page}, {}. {}",
                    markers[page - 1],
                    body.repeat(3)
                )])
                .collect();
            let mut operations = vec![];
            for (row, line) in lines.iter().enumerate() {
                operations.extend([
                    Operation::new("BT", vec![]),
                    Operation::new("Tf", vec!["F1".into(), 12.into()]),
                    Operation::new("Td", vec![72.into(), (720 - 20 * row as i64).into()]),
                    Operation::new("Tj", vec![Object::string_literal(line.as_str())]),
                    Operation::new("ET", vec![]),
                ]);
            }
            let content = Content { operations };
            let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
            page_ids.push(doc.add_object(dictionary! {
                "Type" => "Page",
                "Parent" => pages_id,
                "Resources" => resources_id,
                "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
                "Contents" => content_id,
            }));
        }
        doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Kids" => page_ids.iter().map(|id| Object::Reference(*id)).collect::<Vec<_>>(),
                "Count" => page_ids.len() as i64,
            }),
        );
        let catalog_id = doc.add_object(dictionary! {
            "Type" => "Catalog",
            "Pages" => pages_id,
        });
        doc.trailer.set("Root", catalog_id);
        doc.trailer.set(
            "Info",
            Object::Dictionary(dictionary! {
                "Title" => Object::string_literal("Round Trip"),
                "Author" => Object::string_literal("Pippo Tests"),
            }),
        );

        let path = std::env::temp_dir().join(format!("pippo-{}.pdf", repo::new_id()));
        doc.save(&path).unwrap();
        let result = load_sync(&path, "book-1".into());
        let _ = std::fs::remove_file(&path);
        let (book, sections) = result.unwrap();
        let db = crate::db::open_url("sqlite::memory:").await.unwrap();
        let book = repo::insert_book(&db, book, sections).await.unwrap();
        let sections = repo::list_sections(&db, &book.id).await.unwrap();

        assert_eq!(book.page_count, 8);
        assert_eq!(book.title, "Round Trip");
        assert_eq!(book.author.as_deref(), Some("Pippo Tests"));
        assert_eq!(
            sections
                .iter()
                .map(|s| s.title.as_str())
                .collect::<Vec<_>>(),
            ["Chapter 1", "Chapter 2"]
        );
        assert_eq!(
            sections
                .iter()
                .map(|s| (s.start_page, s.end_page))
                .collect::<Vec<_>>(),
            [(1, 4), (5, 8)]
        );
        assert!(sections[0].text.contains("Page 1,"));
        assert!(sections[0].text.contains("Page 4,"));
        assert!(!sections[0].text.contains("Page 5,"));
        assert!(sections[1].text.contains("Page 8,"));
    }

    #[test]
    fn metadata_cleanup_rejects_empty_and_junk_titles() {
        assert_eq!(
            clean_metadata("  A\n  title ".into()).as_deref(),
            Some("A title")
        );
        assert_eq!(clean_metadata(" \t ".into()), None);
        assert!(junk_title("Untitled"));
        assert!(junk_title("---"));
        assert!(!junk_title("A real title"));
    }
}
