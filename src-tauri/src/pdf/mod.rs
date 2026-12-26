//! Study notes typeset as PDF with Typst: Markdown → Typst markup → pages.

pub mod markdown;
pub mod math;
pub mod theme;
mod world;

use std::{fmt::Write, sync::OnceLock};

use rayon::prelude::*;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use specta::Type;
use typst::{diag::SourceDiagnostic, ecow::EcoVec, foundations::Repr};
use typst_layout::PagedDocument;
use typst_pdf::PdfOptions as TypstPdfOptions;

use crate::error::{AppError, AppResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum PdfTheme {
    Paper,
    Sepia,
    Sage,
    Dusk,
    Night,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum PdfTypeface {
    /// Libertinus Serif.
    Book,
    /// New Computer Modern.
    Classic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum PdfTextSize {
    Small,
    Medium,
    Large,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum PdfPaper {
    A4,
    Letter,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PdfOptions {
    pub theme: PdfTheme,
    pub typeface: PdfTypeface,
    pub text_size: PdfTextSize,
    pub paper: PdfPaper,
    /// Table of contents from the note's headings; skipped below two headings.
    pub contents: bool,
    /// Book title, covered sections and date under the note title.
    pub book_details: bool,
    pub page_numbers: bool,
}

/// What a note PDF shows besides its options.
#[derive(Debug, Clone)]
pub struct NoteDocument {
    pub title: String,
    pub book_title: String,
    /// Titles of the sections the note covers; empty means the whole book.
    pub sections: Vec<String>,
    /// Unix milliseconds of the last edit.
    pub updated_at: i64,
    pub markdown: String,
}

#[derive(Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PdfPreview {
    /// Whether this document has enough headings for a table of contents.
    pub has_contents: bool,
    /// One SVG document per page, painted with stand-in colours.
    pub pages: Vec<String>,
    /// CSS that repaints the stand-ins from `--pdf-<token>` variables, so the
    /// webview can switch themes without a new layout. Mount it once.
    pub style: String,
}

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PdfColor {
    /// CSS variable suffix: `--pdf-<token>`.
    pub token: String,
    pub value: String,
}

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PdfThemeInfo {
    pub value: PdfTheme,
    pub label: String,
    /// Short phrase naming the two colours, e.g. "Cream & umber".
    pub description: String,
    /// SVG of a miniature page typeset in this theme.
    pub preview: String,
    /// The palette the preview pages read through CSS variables.
    pub colors: Vec<PdfColor>,
}

const READING_THEMES: [PdfTheme; 5] = [
    PdfTheme::Paper,
    PdfTheme::Sepia,
    PdfTheme::Sage,
    PdfTheme::Dusk,
    PdfTheme::Night,
];

fn details(doc: &NoteDocument) -> String {
    let mut line = doc.book_title.clone();
    match doc.sections.len() {
        0 => {}
        1..=3 => {
            line.push_str(" · ");
            for (i, section) in doc.sections.iter().enumerate() {
                if i > 0 {
                    line.push_str(", ");
                }
                line.push_str(section);
            }
        }
        count => write!(line, " · {count} sections").unwrap(),
    }
    if let Some(date) = DateTime::<Utc>::from_timestamp_millis(doc.updated_at) {
        write!(line, " · {}", date.format("%-d %b %Y")).unwrap();
    }
    line
}

const MIN_OUTLINE_HEADINGS: usize = 2;

fn source(doc: &NoteDocument, options: &PdfOptions, palette: &theme::Palette) -> String {
    assemble(doc, options, palette, markdown::to_typst(&doc.markdown))
}

fn assemble(
    doc: &NoteDocument,
    options: &PdfOptions,
    palette: &theme::Palette,
    converted: markdown::Converted,
) -> String {
    let preamble = theme::preamble(options, palette);
    let mut src =
        String::with_capacity(math::PRELUDE.len() + preamble.len() + converted.body.len() + 512);
    src.push_str(math::PRELUDE);
    src.push('\n');
    src.push_str(&preamble);
    // Typst's own string representation escapes quotes, backslashes and controls.
    // Never interpolate metadata into a markup block.
    let title = doc.title.as_str().repr();
    writeln!(src, "\n#set document(title: {title})").unwrap();
    // Descender edges keep the details line clear of letters like "g" and "y".
    writeln!(
        src,
        "#block(below: 0.7em, text(size: 2.3em, weight: \"light\", top-edge: \"ascender\", bottom-edge: \"descender\", {title}))"
    )
    .unwrap();
    if options.book_details {
        writeln!(
            src,
            "#block(text(size: 0.86em, fill: note-muted, {}))",
            details(doc).as_str().repr()
        )
        .unwrap();
    }
    src.push_str("#line(length: 100%, stroke: 0.55pt + note-rule)\n\n");
    if options.contents && converted.headings >= MIN_OUTLINE_HEADINGS {
        src.push_str("#outline(title: [Contents], depth: 2)\n\n");
    }
    src.push_str(&converted.body);
    src
}

fn diagnostics(errors: EcoVec<SourceDiagnostic>) -> String {
    let messages = errors
        .iter()
        .map(|d| d.message.as_str())
        .collect::<Vec<_>>()
        .join("; ");
    format!("Could not lay out the PDF: {messages}")
}

fn compile(source: String) -> AppResult<PagedDocument> {
    fn missing(frame: &typst::layout::Frame) -> Option<&str> {
        use typst::layout::FrameItem;
        frame.items().find_map(|(_, item)| match item {
            FrameItem::Group(g) => missing(&g.frame),
            FrameItem::Text(text) => text
                .glyphs
                .iter()
                .find(|g| g.id == 0)
                .and_then(|g| text.text.get(g.range())),
            _ => None,
        })
    }
    fn layout(world: &world::NoteWorld) -> AppResult<PagedDocument> {
        typst::compile::<PagedDocument>(world)
            .output
            .map_err(|e| AppError::Invalid(diagnostics(e)))
    }
    let mut world = world::NoteWorld::new(source);
    let result = layout(&world).and_then(|document| {
        if document.pages().iter().all(|p| missing(&p.frame).is_none()) {
            return Ok(document);
        }
        // Avoid scanning all installed fonts for the common bundled-only case.
        drop(document);
        world.enable_fallbacks();
        let document = layout(&world)?;
        if let Some(glyph) = document.pages().iter().find_map(|p| missing(&p.frame)) {
            return Err(AppError::Invalid(format!("No offline font for “{glyph}”. Install a Noto font for this language and reopen Pippo.")));
        }
        Ok(document)
    });
    // Age out old documents in the long-lived desktop process, but keep recent
    // layout work for adjacent preview/export requests.
    typst::comemo::evict(5);
    result
}

fn pdf(document: &PagedDocument) -> AppResult<Vec<u8>> {
    typst_pdf::pdf(document, &TypstPdfOptions::default())
        .map_err(|e| AppError::Invalid(diagnostics(e)))
}

/// Page SVGs for the export preview, laid out once for every theme: they use
/// stand-in colours that `style` maps to `--pdf-<token>`.
/// CPU-bound: call from a blocking thread.
pub fn preview(doc: &NoteDocument, options: &PdfOptions) -> AppResult<PdfPreview> {
    let converted = markdown::to_typst(&doc.markdown);
    let has_contents = converted.headings >= MIN_OUTLINE_HEADINGS;
    let document = compile(assemble(doc, options, &theme::PREVIEW, converted))?;
    let svg_options = typst_svg::SvgOptions::default();
    let pages = document
        .pages()
        .par_iter()
        .map(|page| typst_svg::svg(page, &svg_options))
        .collect();
    Ok(PdfPreview {
        has_contents,
        pages,
        style: theme::PREVIEW.recolor_css(),
    })
}

/// PDF bytes. CPU-bound: call from a blocking thread.
pub fn export(doc: &NoteDocument, options: &PdfOptions) -> AppResult<Vec<u8>> {
    pdf(&compile(source(
        doc,
        options,
        theme::palette(options.theme),
    ))?)
}

/// Every theme with its miniature preview, computed once and cached.
pub fn themes() -> AppResult<Vec<PdfThemeInfo>> {
    static THEMES: OnceLock<Vec<PdfThemeInfo>> = OnceLock::new();
    if let Some(cached) = THEMES.get() {
        return Ok(cached.clone());
    }
    let previews = READING_THEMES
        .into_iter()
        .map(miniature)
        .collect::<Result<_, _>>()
        .map_err(AppError::Invalid)?;
    Ok(THEMES.get_or_init(|| previews).clone())
}

fn miniature(value: PdfTheme) -> Result<PdfThemeInfo, String> {
    let palette = theme::palette(value);
    let options = PdfOptions {
        theme: value,
        typeface: PdfTypeface::Book,
        text_size: PdfTextSize::Small,
        paper: PdfPaper::A4,
        contents: false,
        book_details: false,
        page_numbers: false,
    };
    let mut src = theme::preamble(&options, palette);
    src.push_str(
        r#"
#set page(width: 120pt, height: 160pt, margin: 13pt)
#set text(size: 8pt)
#text(15pt)[Field notes]

#line(length: 100%, stroke: 0.5pt + note-rule)

#text(fill: note-accent, weight: "bold")[Observation]

The light changes slowly at the edge of the woods.
"#,
    );
    let doc = compile(src).map_err(|e| e.to_string())?;
    let page = doc
        .pages()
        .first()
        .ok_or("Could not lay out the PDF: empty theme preview")?;
    Ok(PdfThemeInfo {
        value,
        label: palette.label.into(),
        description: palette.description.into(),
        preview: typst_svg::svg(page, &Default::default()),
        colors: palette
            .tokens()
            .into_iter()
            .map(|(token, value)| PdfColor {
                token: token.into(),
                value: value.into(),
            })
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note() -> NoteDocument {
        NoteDocument {
            title: "Field notes".into(),
            book_title: "Botany".into(),
            sections: vec![],
            updated_at: 1796774400000,
            markdown: String::new(),
        }
    }

    fn options() -> PdfOptions {
        PdfOptions {
            theme: PdfTheme::Paper,
            typeface: PdfTypeface::Book,
            text_size: PdfTextSize::Medium,
            paper: PdfPaper::A4,
            contents: true,
            book_details: true,
            page_numbers: true,
        }
    }

    fn converted(body: &str, headings: usize) -> markdown::Converted {
        markdown::Converted {
            body: body.into(),
            headings,
        }
    }

    #[test]
    fn all_layouts_export() {
        let sample = r#"= Fieldwork
A #link("https://example.org")[reference] and $x^2$.

== Record
#quote(block: true)[Look twice.]

#raw(block: true, lang: "rust", "let x = 2;")

#table(columns: 2, table.header([Site], [Count]), [A], [2])"#;
        for theme in READING_THEMES {
            for typeface in [PdfTypeface::Book, PdfTypeface::Classic] {
                for paper in [PdfPaper::A4, PdfPaper::Letter] {
                    let options = PdfOptions {
                        theme,
                        typeface,
                        paper,
                        ..options()
                    };
                    let doc = compile(assemble(
                        &note(),
                        &options,
                        theme::palette(options.theme),
                        converted(sample, 2),
                    ))
                    .unwrap();
                    assert!(pdf(&doc).unwrap().starts_with(b"%PDF"));
                }
            }
        }
    }

    #[test]
    fn display_math_stays_inside_the_printable_area() {
        use typst::layout::{Abs, Frame, FrameItem, Point};
        fn inspect(frame: &Frame, origin: Point, page: &Frame, text: &mut String) {
            for (offset, item) in frame.items() {
                let pos = origin + *offset;
                match item {
                    FrameItem::Group(group) => inspect(&group.frame, pos, page, text),
                    FrameItem::Text(run) => {
                        // Allow a point for glyph overhang beyond its advance.
                        assert!(pos.x >= Abs::cm(2.2) - Abs::pt(1.0));
                        assert!(pos.x + run.width() <= page.width() - Abs::cm(2.2) + Abs::pt(1.0));
                        assert!(pos.y >= Abs::cm(2.4));
                        assert!(pos.y <= page.height() - Abs::cm(2.4) + Abs::pt(1.0));
                        text.push_str(&run.text);
                    }
                    _ => {}
                }
            }
        }
        let options = PdfOptions {
            page_numbers: false,
            text_size: PdfTextSize::Large,
            ..options()
        };
        let preamble = theme::preamble(&options, theme::palette(options.theme));
        let wide = format!("{}12345", "1 + ".repeat(75));
        let tall = format!(
            r"\begin{{align*}}{}2 &= 67890\end{{align*}}",
            r"1 &= 1 \\ ".repeat(80)
        );
        for (formula, ending, paginated) in [(wide, "12345", false), (tall, "67890", true)] {
            let equation = math::to_typst(&formula, true);
            assert!(equation.starts_with("$ "), "{equation}");
            let doc = compile(format!("{}\n{preamble}\n{equation}", math::PRELUDE)).unwrap();
            assert_eq!(doc.pages().len() > 1, paginated);
            let mut text = String::new();
            for page in doc.pages() {
                text.clear();
                inspect(&page.frame, Point::zero(), &page.frame, &mut text);
            }
            assert!(text.ends_with(ending), "{text}");
        }
    }

    #[test]
    fn offline_font_covers_multilingual_notes() {
        let mut doc = note();
        doc.title = "植物学".into();
        doc.markdown = "## 葉と根\n\n植物生长。 한국어".into();
        assert!(export(&doc, &options()).unwrap().starts_with(b"%PDF"));
    }
    #[test]
    fn preview_and_export_share_paginated_markdown() {
        let mut doc = note();
        doc.markdown = format!(
            "## Roots\n{}\n\n## Leaves\nInline $x^2$.\n",
            "A short observation about the soil.\n\n".repeat(80)
        );
        let options = options();
        let svg = preview(&doc, &options).unwrap();
        let bytes = export(&doc, &options).unwrap();
        let pdf = lopdf::Document::load_mem(&bytes).unwrap();
        assert!(svg.has_contents);
        assert!(svg.pages.len() > 1);
        assert!(svg.pages.iter().all(|p| p.starts_with("<svg")));
        assert_eq!(svg.pages.len(), pdf.get_pages().len());
    }

    #[test]
    fn compile_reports_layout_diagnostics() {
        let err = compile("#missing-symbol".into()).unwrap_err();
        assert!(
            matches!(err, AppError::Invalid(msg) if msg.starts_with("Could not lay out the PDF: ") && msg.contains("missing-symbol"))
        );
    }

    #[test]
    fn title_is_literal_in_exported_metadata() {
        let mut note = note();
        note.title = r#"Read \"]#panic("no") // Étude"#.into();
        note.book_title = note.title.clone();
        note.sections.push(note.title.clone());
        let doc = compile(assemble(
            &note,
            &options(),
            theme::palette(PdfTheme::Paper),
            converted("Hello", 0),
        ))
        .unwrap();
        let pdf = lopdf::Document::load_mem(&pdf(&doc).unwrap()).unwrap();
        let info = pdf.trailer.get(b"Info").unwrap().as_reference().unwrap();
        let title = pdf.get_dictionary(info).unwrap().get(b"Title").unwrap();
        assert_eq!(lopdf::decode_text_string(title).unwrap(), note.title);
    }

    #[test]
    fn outline_needs_two_headings_and_permission() {
        for (enabled, count, expected) in [
            (true, 0, false),
            (true, 1, false),
            (true, 2, true),
            (false, 3, false),
        ] {
            let options = PdfOptions {
                contents: enabled,
                ..options()
            };
            let src = assemble(
                &note(),
                &options,
                theme::palette(options.theme),
                converted("Body", count),
            );
            assert_eq!(
                src.contains("#outline(title: [Contents], depth: 2)"),
                expected
            );
        }
    }

    #[test]
    fn details_summarize_covered_sections() {
        let mut doc = note();
        assert_eq!(details(&doc), "Botany · 9 Dec 2026");
        doc.sections = ["Roots", "Stems", "Leaves"].map(String::from).into();
        assert_eq!(details(&doc), "Botany · Roots, Stems, Leaves · 9 Dec 2026");
        doc.sections.push("Fruit".into());
        assert_eq!(details(&doc), "Botany · 4 sections · 9 Dec 2026");
    }

    #[test]
    fn miniatures_are_standalone_svg() {
        let themes = themes().unwrap();
        assert_eq!(themes.len(), 5);
        assert!(themes.iter().all(|t| t.preview.starts_with("<svg")
            && t.preview.contains(r#"viewBox="0 0 120 160""#)
            && t.preview.ends_with("</svg>")));
    }

    /// Every colour in a preview must be a stand-in the stylesheet repaints,
    /// or switching themes would leave parts of the page in the wrong palette.
    #[test]
    fn preview_paints_only_recolourable_stand_ins() {
        let mut doc = note();
        doc.markdown = "## Roots\n\nA [link](https://example.org), `code`, $x^2$.\n\n> Quote\n\n| A | B |\n|--|--|\n| 1 | 2 |\n\n```rust\n// note\nlet x = \"s\";\n```\n\n---\n\n## Leaves\n\nText.".into();
        let stand_ins: Vec<String> = theme::PREVIEW
            .tokens()
            .into_iter()
            .map(|(_, hex)| hex)
            .chain(theme::PREVIEW.folio)
            .map(str::to_ascii_lowercase)
            .collect();
        let options = PdfOptions {
            page_numbers: false,
            ..options()
        };
        let preview = preview(&doc, &options).unwrap();
        let page = &preview.pages[0];
        assert!(
            preview.style.contains("var(--pdf-page)") && preview.style.contains("var(--pdf-folio")
        );
        for attr in ["fill=\"#", "stroke=\"#"] {
            for (i, _) in page.match_indices(attr) {
                let start = i + attr.len() - 1;
                let hex = &page[start..start + 7];
                assert!(stand_ins.iter().any(|s| s == hex), "unmapped colour {hex}");
            }
        }
    }

    #[test]
    #[ignore = "manual ten-page layout timing"]
    fn time_ten_pages() {
        let body = (1..=10)
            .map(|n| format!("= Observation {n}\n#lorem(330)"))
            .collect::<Vec<_>>()
            .join("\n#pagebreak()\n");
        let options = PdfOptions {
            contents: false,
            ..options()
        };
        let src = assemble(
            &note(),
            &options,
            theme::palette(options.theme),
            converted(&body, 10),
        );
        let start = std::time::Instant::now();
        let doc = compile(src).unwrap();
        eprintln!(
            "Layout of {} pages: {:?}",
            doc.pages().len(),
            start.elapsed()
        );
        assert_eq!(doc.pages().len(), 10);
    }
}
