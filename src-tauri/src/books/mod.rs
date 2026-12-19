//! PDF import: parsing, metadata, cleanup and deterministic section splitting.

pub mod clean;
mod extract;
pub mod split;

use std::fs::{self, File};
use std::path::{Path, PathBuf};

use lopdf::{Document, Object};

use crate::db::models::{Book, BookSection};
use crate::db::repo;
use crate::error::{AppError, AppResult};

type BookImport = (repo::Create<Book>, Vec<repo::Create<BookSection>>);

const MAX_IMPORTS: u32 = 2;
static IMPORTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(MAX_IMPORTS as usize);

/// Startup recovery must never mistake an in-flight snapshot for an abandoned one.
pub(crate) async fn pause_imports() -> AppResult<tokio::sync::SemaphorePermit<'static>> {
    IMPORTS
        .acquire_many(MAX_IMPORTS)
        .await
        .map_err(|e| AppError::Io(e.to_string()))
}

/// Keep the staged name until the DB transaction resolves. If interrupted,
/// recovery can identify the pending import without sweeping unrelated PDFs.
pub(crate) async fn import_pdf(
    source: PathBuf,
    dir: PathBuf,
    db: &toasty::Db,
) -> AppResult<(Book, i64)> {
    let permit = IMPORTS
        .acquire()
        .await
        .map_err(|e| AppError::Io(e.to_string()))?;
    let id = repo::new_id();
    let destination = storage_path(&dir, &id);
    let ((book, sections), staged, destination, _permit) = tokio::task::spawn_blocking(move || {
        let snapshot = Snapshot::copy(&source, &destination)?;
        let draft = load_sync(&snapshot.path, &source, id)?;
        let staged = snapshot.publish(&destination)?;
        Ok::<_, AppError>((draft, staged, destination, permit))
    })
    .await
    .map_err(|e| AppError::Invalid(format!("could not parse PDF: {e}")))??;
    let count = sections.len() as i64;
    let result = repo::insert_book(db, book, sections).await;
    if let Err(error) = &result {
        // On cancellation or cleanup failure leave the marker for recovery.
        tokio::fs::remove_file(destination)
            .await
            .map_err(|e| AppError::Io(format!("{error}; could not remove failed import: {e}")))?;
    }
    if let Err(e) = tokio::fs::remove_file(&staged).await {
        eprintln!("Could not clean up {}: {e}", staged.display());
    }
    result.map(|book| (book, count))
}

struct Snapshot {
    path: PathBuf,
}

impl Snapshot {
    fn copy(source: &Path, destination: &Path) -> AppResult<Self> {
        let input = File::open(source)?;
        if !input.metadata()?.is_file() {
            return Err(AppError::Invalid("Choose a PDF file.".into()));
        }
        Self::write(input, destination)
    }

    fn write(mut input: impl std::io::Read, destination: &Path) -> AppResult<Self> {
        let path = destination.with_extension("importing");
        fs::create_dir_all(path.parent().expect("managed books directory"))?;
        let file = File::create_new(&path)?;
        let staged = Self { path };
        let mut output = file;
        std::io::copy(&mut input, &mut output)?;
        output.sync_all()?;
        Ok(staged)
    }

    fn publish(mut self, destination: &Path) -> std::io::Result<PathBuf> {
        // Atomic, no overwrite, and no second copy of a potentially large PDF.
        fs::hard_link(&self.path, destination)?;
        Ok(std::mem::take(&mut self.path))
    }
}

impl Drop for Snapshot {
    fn drop(&mut self) {
        if !self.path.as_os_str().is_empty() {
            if let Err(e) = fs::remove_file(&self.path) {
                eprintln!("Could not clean up {}: {e}", self.path.display());
            }
        }
    }
}

fn load_sync(snapshot: &Path, source: &Path, book_id: String) -> AppResult<BookImport> {
    let document = Document::load(snapshot).map_err(|error| match error {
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
    let file_name = source
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "book.pdf".into());
    let title = metadata_field(&document, b"Title")
        .and_then(clean_metadata)
        .filter(|title| !junk_title(title))
        .unwrap_or_else(|| {
            source
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
                .unwrap_or_else(|| "Untitled".into())
        });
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

    struct TestDir(PathBuf);

    impl TestDir {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!("pippo-{}", repo::new_id()));
            fs::create_dir(&dir).unwrap();
            Self(dir)
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn generated_pdf() -> Document {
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
            // Multiple lines in a single text object, including horizontal
            // positioning within words and both relative and absolute moves.
            let mut operations = vec![
                Operation::new("BT", vec![]),
                Operation::new("Tf", vec!["F1".into(), 12.into()]),
                Operation::new("Td", vec![72.into(), 720.into()]),
            ];
            if page == 1 || page == 5 {
                let heading = if page == 1 { "Chapter 1" } else { "Chapter 2" };
                operations.extend([
                    Operation::new("Tj", vec![Object::string_literal(heading)]),
                    Operation::new(
                        if page == 1 { "Td" } else { "TD" },
                        vec![0.into(), (-20).into()],
                    ),
                ]);
            }
            let matrix = |x: i64, y: i64| {
                Operation::new(
                    "Tm",
                    vec![1.into(), 0.into(), 0.into(), 1.into(), x.into(), y.into()],
                )
            };
            operations.extend([
                Operation::new("Tj", vec![Object::string_literal("Pa")]),
                Operation::new("Td", vec![14.into(), 0.into()]),
                Operation::new(
                    "Tj",
                    vec![Object::string_literal(format!(
                        "ge {page}, {}.",
                        markers[page - 1]
                    ))],
                ),
                matrix(72, 680),
                Operation::new("Tj", vec![Object::string_literal("The quick bro")]),
                matrix(144, 680),
                Operation::new("Tj", vec![Object::string_literal("wn fox.")]),
                Operation::new("TD", vec![(-72).into(), Object::Real(-16.5)]),
                Operation::new(
                    "Tj",
                    vec![Object::string_literal(format!(
                        "{}{}",
                        body.repeat(3),
                        markers[page - 1]
                    ))],
                ),
                Operation::new("ET", vec![]),
            ]);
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

        doc
    }

    #[tokio::test]
    async fn round_trips_a_generated_pdf() {
        let dir = TestDir::new();
        let path = dir.0.join("original.pdf");
        generated_pdf().save(&path).unwrap();
        let db = crate::db::open_url("sqlite::memory:").await.unwrap();
        let (book, _) = import_pdf(path.clone(), dir.0.clone(), &db).await.unwrap();
        let sections = repo::list_sections(&db, &book.id).await.unwrap();
        let pdf = storage_path(&dir.0, &book.id);
        assert_eq!(fs::read(&pdf).unwrap(), fs::read(path).unwrap());
        assert!(!pdf.with_extension("importing").exists());
        assert_eq!(book.file_name, "original.pdf");
        assert!(sections[0].text.starts_with(
            "Chapter 1\n\nPage 1, alpha. The quick brown fox. The quick brown fox jumps"
        ));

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

    #[tokio::test]
    async fn source_replacement_cannot_change_the_snapshot_or_fallback_title() {
        let dir = TestDir::new();
        let source = dir.0.join("Exercises.pdf");
        let mut doc = generated_pdf();
        doc.trailer.remove(b"Info");
        doc.save(&source).unwrap();
        let snapshot = Snapshot::copy(&source, &storage_path(&dir.0, "snapshot")).unwrap();
        fs::write(&source, b"replaced").unwrap();
        let (draft, sections) = load_sync(&snapshot.path, &source, "snapshot".into()).unwrap();
        let db = crate::db::open_url("sqlite::memory:").await.unwrap();
        let book = repo::insert_book(&db, draft, sections).await.unwrap();
        assert_eq!(book.title, "Exercises");
        assert_eq!(book.file_name, "Exercises.pdf");
        assert_eq!(book.page_count, 8);
    }

    #[test]
    fn failed_copy_cleans_only_its_own_partial_file() {
        use std::io::Read;
        let dir = TestDir::new();
        let dest = storage_path(&dir.0, "failed");
        let write_only = File::create(dir.0.join("write-only")).unwrap();
        let failing_input = (&b"partial"[..]).chain(write_only);
        assert!(matches!(
            Snapshot::write(failing_input, &dest),
            Err(AppError::Io(_))
        ));
        assert!(!dest.with_extension("importing").exists());
        let first = Snapshot::write(&b"first"[..], &dest).unwrap();
        assert!(matches!(
            Snapshot::write(&b"second"[..], &dest),
            Err(AppError::Io(_))
        ));
        assert_eq!(fs::read(&first.path).unwrap(), b"first");
        fs::write(&dest, b"existing").unwrap();
        assert!(first.publish(&dest).is_err());
        assert_eq!(fs::read(&dest).unwrap(), b"existing");
    }

    #[tokio::test]
    async fn failed_imports_leave_no_files_or_rows() {
        let dir = TestDir::new();
        let source = dir.0.join("example.pdf");
        let db = crate::db::open_url("sqlite::memory:").await.unwrap();
        let import = || import_pdf(source.clone(), dir.0.clone(), &db);
        assert!(matches!(import().await, Err(AppError::Io(_))));
        fs::write(&source, b"not a PDF").unwrap();
        assert!(matches!(import().await, Err(AppError::Invalid(_))));
        generated_pdf().save(&source).unwrap();
        toasty::sql::statement("CREATE TRIGGER reject_section BEFORE INSERT ON book_sections BEGIN SELECT RAISE(ABORT, 'forced failure'); END")
            .exec(&mut db.clone()).await.unwrap();
        assert!(matches!(import().await, Err(AppError::Database(_))));
        assert!(repo::list_books(&db).await.unwrap().is_empty());
        assert!(fs::read_dir(dir.0.join("books")).unwrap().next().is_none());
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
