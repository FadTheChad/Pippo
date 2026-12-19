//! The Typst `World`: one in-memory source plus bundled and offline fallback fonts.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, OnceLock};

use chrono::{DateTime, Datelike, Local, TimeDelta};
use typst::diag::{FileError, FileResult, PackageError};
use typst::foundations::{Bytes, Datetime, Duration};
use typst::syntax::{FileId, Source, VirtualRoot};
use typst::text::{Font, FontBook, FontInfo};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World};

static LIBRARY: LazyLock<LazyHash<Library>> = LazyLock::new(|| LazyHash::new(Library::default()));

static BUNDLED: LazyLock<Vec<Font>> = LazyLock::new(|| {
    typst_assets::fonts()
        .chain(std::iter::once(
            include_bytes!("../../fonts/NotoSansCJKsc-Regular.otf").as_slice(),
        ))
        .map(Bytes::new)
        .flat_map(Font::iter)
        .collect()
});
static BOOK: LazyLock<LazyHash<FontBook>> =
    LazyLock::new(|| LazyHash::new(FontBook::from_fonts(BUNDLED.iter())));

struct FontFile {
    path: PathBuf,
    bytes: OnceLock<Option<Bytes>>,
}

struct Face {
    file: Arc<FontFile>,
    index: u32,
    font: OnceLock<Option<Font>>,
}

impl Face {
    fn load(&self) -> Option<Font> {
        self.font
            .get_or_init(|| {
                let data = self
                    .file
                    .bytes
                    .get_or_init(|| std::fs::read(&self.file.path).ok().map(Bytes::new));
                Font::new(data.clone()?, self.index)
            })
            .clone()
    }
}

struct Fallbacks {
    book: LazyHash<FontBook>,
    faces: Vec<Face>,
}

impl Fallbacks {
    // Typst selects by Unicode coverage and style. Index metadata only; the
    // selected faces of a collection share one lazily loaded backing buffer.
    fn index(system: &fontdb::Database) -> Self {
        let mut book = FontBook::from_fonts(BUNDLED.iter());
        let mut files = HashMap::new();
        let mut faces = Vec::new();
        for face in system.faces() {
            let fontdb::Source::File(path) = &face.source else {
                continue;
            };
            let Some(info) = system.with_face_data(face.id, FontInfo::new).flatten() else {
                continue;
            };
            if info.is_last_resort() {
                continue;
            }
            let file = files.entry(path).or_insert_with(|| {
                Arc::new(FontFile {
                    path: path.clone(),
                    bytes: OnceLock::new(),
                })
            });
            book.push(info);
            faces.push(Face {
                file: Arc::clone(file),
                index: face.index,
                font: OnceLock::new(),
            });
        }
        Self {
            book: LazyHash::new(book),
            faces,
        }
    }
}

static FALLBACKS: LazyLock<Fallbacks> = LazyLock::new(|| {
    let mut system = fontdb::Database::new();
    system.load_system_fonts();
    Fallbacks::index(&system)
});

pub(super) struct NoteWorld {
    fallbacks: Option<&'static Fallbacks>,
    source: Source,
    bytes: Bytes,
    now: DateTime<Local>,
}

impl NoteWorld {
    pub(super) fn new(text: String) -> Self {
        let source = Source::detached(text);
        let bytes = Bytes::from_string(source.clone());
        Self {
            fallbacks: None,
            source,
            bytes,
            now: Local::now(),
        }
    }

    pub(super) fn enable_fallbacks(&mut self) {
        self.fallbacks = Some(&FALLBACKS);
    }
}

fn missing(id: FileId) -> FileError {
    match id.root() {
        VirtualRoot::Project => FileError::NotFound(id.vpath().get_with_slash().into()),
        VirtualRoot::Package(spec) => FileError::Package(PackageError::NotFound(spec.clone())),
    }
}

impl World for NoteWorld {
    fn library(&self) -> &LazyHash<Library> {
        &LIBRARY
    }

    fn book(&self) -> &LazyHash<FontBook> {
        self.fallbacks.map_or(&BOOK, |fonts| &fonts.book)
    }

    fn main(&self) -> FileId {
        self.source.id()
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        (id == self.main())
            .then(|| self.source.clone())
            .ok_or_else(|| missing(id))
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        (id == self.main())
            .then(|| self.bytes.clone())
            .ok_or_else(|| missing(id))
    }

    fn font(&self, index: usize) -> Option<Font> {
        if let Some(font) = BUNDLED.get(index) {
            return Some(font.clone());
        }
        self.fallbacks?.faces.get(index - BUNDLED.len())?.load()
    }

    fn today(&self, offset: Option<Duration>) -> Option<Datetime> {
        let date = match offset {
            None => self.now.date_naive(),
            Some(offset) => {
                let seconds = offset.seconds();
                let magnitude = std::time::Duration::try_from_secs_f64(seconds.abs()).ok()?;
                let delta = TimeDelta::from_std(magnitude).ok()?;
                self.now
                    .naive_utc()
                    .checked_add_signed(if seconds < 0.0 { -delta } else { delta })?
                    .date()
            }
        };
        Datetime::from_ymd(date.year(), date.month() as u8, date.day() as u8)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use typst::syntax::{RootedPath, VirtualPath};

    #[test]
    fn installed_faces_are_indexed_without_loading_duplicate_file_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("installed.ttf");
        let data = typst_assets::fonts().next().unwrap();
        std::fs::write(&path, data).unwrap();
        let mut db = fontdb::Database::new();
        db.load_font_file(&path).unwrap();
        // A second face record backed by the same file, as in a TTC.
        let second = db.faces().next().unwrap().clone();
        db.push_face_info(second);
        let fonts = Fallbacks::index(&db);
        assert!(fonts.faces[0].file.bytes.get().is_none());
        let first = fonts.faces[0].load().unwrap();
        let second = fonts.faces[1].load().unwrap();
        assert!(std::ptr::eq(
            first.data().as_slice(),
            second.data().as_slice()
        ));
        assert_eq!(fonts.book.info(BUNDLED.len()), Some(first.info()));
    }

    #[test]
    fn only_the_main_source_is_readable() {
        let world = NoteWorld::new("Résumé".into());
        assert_eq!(world.source(world.main()).unwrap().text(), "Résumé");
        assert_eq!(
            world.file(world.main()).unwrap().as_slice(),
            "Résumé".as_bytes()
        );
        for root in [
            VirtualRoot::Project,
            VirtualRoot::Package("@preview/demo:1.0.0".parse().unwrap()),
        ] {
            let id = RootedPath::new(root, VirtualPath::new("other.typ").unwrap()).intern();
            assert_eq!(world.source(id).unwrap_err(), missing(id));
            assert_eq!(world.file(id).unwrap_err(), missing(id));
        }
    }

    #[test]
    fn date_offset_can_cross_midnight() {
        let mut world = NoteWorld::new(String::new());
        world.now = "2024-03-01T00:15:00Z"
            .parse::<DateTime<Utc>>()
            .unwrap()
            .with_timezone(&Local);
        let offset = Duration::construct(0, -30, 0, 0, 0);
        assert_eq!(world.today(Some(offset)), Datetime::from_ymd(2024, 2, 29));
    }
}
