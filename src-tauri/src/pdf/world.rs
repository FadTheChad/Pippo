//! The Typst `World`: one in-memory source plus bundled fonts.

use std::sync::LazyLock;

use chrono::{DateTime, Datelike, Local, TimeDelta};
use typst::diag::{FileError, FileResult, PackageError};
use typst::foundations::{Bytes, Datetime, Duration};
use typst::syntax::{FileId, Source, VirtualRoot};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World};

static LIBRARY: LazyLock<LazyHash<Library>> = LazyLock::new(|| LazyHash::new(Library::default()));

struct BundledFonts {
    fonts: Vec<Font>,
    book: LazyHash<FontBook>,
}

static FONTS: LazyLock<BundledFonts> = LazyLock::new(|| {
    let mut fonts: Vec<_> = typst_assets::fonts()
        .chain(std::iter::once(
            include_bytes!("../../fonts/NotoSansCJKsc-Regular.otf").as_slice(),
        ))
        .map(Bytes::new)
        .flat_map(Font::iter)
        .collect();
    // Offline fallback faces for scripts absent from the two book typefaces.
    let mut system = fontdb::Database::new();
    system.load_system_fonts();
    for name in [
        "Noto Sans CJK SC",
        "Noto Sans CJK JP",
        "Noto Sans CJK KR",
        "Noto Sans SC",
        "Noto Sans JP",
        "Noto Sans KR",
        "PingFang SC",
        "Hiragino Sans",
        "Apple SD Gothic Neo",
        "Microsoft YaHei",
        "Yu Gothic",
        "Malgun Gothic",
        "WenQuanYi Zen Hei",
        "Noto Sans Devanagari",
        "Noto Naskh Arabic",
        "Noto Sans Hebrew",
        "Noto Sans Thai",
        "Arial Unicode MS",
    ] {
        let query = fontdb::Query {
            families: &[fontdb::Family::Name(name)],
            ..Default::default()
        };
        if let Some(face) = system
            .query(&query)
            .and_then(|id| {
                system.with_face_data(id, |data, index| {
                    Font::new(Bytes::new(data.to_vec()), index)
                })
            })
            .flatten()
        {
            fonts.push(face);
        }
    }
    let book = LazyHash::new(FontBook::from_fonts(&fonts));
    BundledFonts { fonts, book }
});

pub(super) struct NoteWorld {
    source: Source,
    bytes: Bytes,
    now: DateTime<Local>,
}

impl NoteWorld {
    pub(super) fn new(text: String) -> Self {
        let source = Source::detached(text);
        let bytes = Bytes::from_string(source.clone());
        Self {
            source,
            bytes,
            now: Local::now(),
        }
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
        &FONTS.book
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
        FONTS.fonts.get(index).cloned()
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
