//! Reading palettes and the Typst preamble that styles a note document.

use super::{PdfOptions, PdfPaper, PdfTextSize, PdfTheme, PdfTypeface};

pub(super) struct Palette {
    pub(super) label: &'static str,
    pub(super) description: &'static str,
    pub(super) fill: &'static str,
    pub(super) ink: &'static str,
    pub(super) muted: &'static str,
    pub(super) rule: &'static str,
    pub(super) code: &'static str,
    pub(super) accent: &'static str,
    /// Page-number colour when it differs from `muted`: the preview's own
    /// stand-in, so the webview can hide numbers without a new layout.
    pub(super) folio: Option<&'static str>,
}

/// Stand-in colours for the preview. The webview repaints each one from its
/// token, so switching themes never lays the document out again.
pub(super) const PREVIEW: Palette = Palette {
    label: "",
    description: "",
    fill: "#fa0001",
    ink: "#fa0002",
    muted: "#fa0003",
    rule: "#fa0004",
    code: "#fa0005",
    accent: "#fa0006",
    folio: Some("#fa0007"),
};

impl Palette {
    /// Colour roles by token name; the webview reads them as `--pdf-<token>`.
    pub(super) fn tokens(&self) -> [(&'static str, &'static str); 6] {
        [
            ("page", self.fill),
            ("ink", self.ink),
            ("muted", self.muted),
            ("rule", self.rule),
            ("code", self.code),
            ("accent", self.accent),
        ]
    }

    /// CSS mapping this palette's colours, as typst-svg writes them in
    /// `fill`/`stroke` attributes, to `--pdf-<token>` variables, scoped to
    /// `.pdf-preview`. Page numbers read `--pdf-folio`, which the webview sets
    /// to `transparent` to hide them.
    pub(super) fn recolor_css(&self) -> String {
        let folio = self.folio.map(|hex| ("folio", hex));
        let mut css = String::new();
        for (token, hex) in self.tokens().into_iter().chain(folio) {
            let hex = hex.to_ascii_lowercase();
            let value = if token == "folio" {
                "var(--pdf-folio, var(--pdf-muted))".to_owned()
            } else {
                format!("var(--pdf-{token})")
            };
            for property in ["fill", "stroke"] {
                css.push_str(&format!(
                    ".pdf-preview [{property}=\"{hex}\"]{{{property}:{value}}}"
                ));
            }
        }
        css
    }
}

pub(super) fn palette(theme: PdfTheme) -> &'static Palette {
    match theme {
        PdfTheme::Paper => &Palette {
            label: "Paper",
            description: "Warm white & slate blue",
            fill: "#F9F7F1",
            ink: "#302E2A",
            muted: "#68645D",
            rule: "#CFCCC3",
            code: "#EFEDE6",
            accent: "#496078",
            folio: None,
        },
        PdfTheme::Sepia => &Palette {
            label: "Sepia",
            description: "Cream & terracotta",
            fill: "#F6EBD8",
            ink: "#3F3128",
            muted: "#705D4D",
            rule: "#D2C2AA",
            code: "#EEE0CA",
            accent: "#884C38",
            folio: None,
        },
        PdfTheme::Sage => &Palette {
            label: "Sage",
            description: "Pale sage & moss",
            fill: "#EAF0E7",
            ink: "#293A32",
            muted: "#58665B",
            rule: "#BFCEC0",
            code: "#E0E7DB",
            accent: "#456240",
            folio: None,
        },
        PdfTheme::Dusk => &Palette {
            label: "Dusk",
            description: "Blue slate & lavender",
            fill: "#28313E",
            ink: "#E1E5EA",
            muted: "#B0BAC8",
            rule: "#505C6C",
            code: "#323C4A",
            accent: "#BCC2EA",
            folio: None,
        },
        PdfTheme::Night => &Palette {
            label: "Night",
            description: "Warm charcoal & amber",
            fill: "#302D29",
            ink: "#EBE3D4",
            muted: "#BDB4A6",
            rule: "#585249",
            code: "#3A3630",
            accent: "#DEC08B",
            folio: None,
        },
    }
}

pub(super) fn preamble(options: &PdfOptions, p: &Palette) -> String {
    let paper = match options.paper {
        PdfPaper::A4 => "a4",
        PdfPaper::Letter => "us-letter",
    };
    let font = match options.typeface {
        PdfTypeface::Book => "Libertinus Serif",
        PdfTypeface::Classic => "New Computer Modern",
    };
    let size = match options.text_size {
        PdfTextSize::Small => "10pt",
        PdfTextSize::Medium => "11pt",
        PdfTextSize::Large => "12.5pt",
    };
    // The preview always lays page numbers out; the webview hides them.
    let footer = if options.page_numbers || p.folio.is_some() {
        r#"context align(center, text(size: 0.82em, fill: note-folio, counter(page).display("1 / 1", both: true)))"#
    } else {
        "none"
    };

    // Typst 0.15.1 accepts tmTheme plist bytes directly. The default foreground
    // and background aren't painted by the highlighter: set both on raw below.
    format!(
        r#"#let note-ink = rgb("{ink}")
#let note-accent = rgb("{accent}")
#let note-muted = rgb("{muted}")
#let note-rule = rgb("{rule}")
#let note-code = rgb("{code}")
#let note-folio = rgb("{folio}")
#set text(font: "{font}", size: {size}, fill: note-ink)
#set page(paper: "{paper}", fill: rgb("{fill}"), margin: (x: 2.2cm, y: 2.4cm), footer: {footer})
#set par(leading: 0.75em, spacing: 0.9em, justify: false)
#show math.equation: set text(font: "New Computer Modern Math")
#show math.equation: set block(breakable: true)
// Shrink only oversized display math. A scaled box would trap all rows on
// one page, so change the type size instead and let Typst paginate normally.
#show math.equation.where(block: true): it => layout(space => {{
  let width = measure(it).width
  if width > space.width {{
    text(size: 0.99em * (space.width / width), it)
  }} else {{ it }}
}})
#show heading: set text(fill: note-ink)
#show heading.where(level: 1): set block(stroke: (left: 1pt + note-accent), inset: (left: 0.55em))
#set outline(indent: 1.1em)
#show link: set text(fill: note-accent)
#set line(stroke: 0.5pt + note-rule)
#show quote.where(block: true): block.with(stroke: (left: 0.8pt + note-accent))
#set table(stroke: 0.45pt + note-rule, inset: (x: 0.55em, y: 0.35em))
#show table.cell.where(y: 0): set text(weight: "bold")
#set raw(theme: bytes("<plist version=\"1.0\"><dict><key>settings</key><array>
<dict><key>settings</key><dict><key>foreground</key><string>{ink}</string></dict></dict>
<dict><key>scope</key><string>keyword, storage, constant, string</string><key>settings</key><dict><key>foreground</key><string>{accent}</string></dict></dict>
<dict><key>scope</key><string>comment</string><key>settings</key><dict><key>foreground</key><string>{muted}</string></dict></dict>
</array></dict></plist>"))
#show raw: set text(font: "DejaVu Sans Mono", fill: note-ink)
#show raw.where(block: true): block.with(width: 100%, fill: note-code, radius: 3pt, inset: 0.8em)
"#,
        ink = p.ink,
        accent = p.accent,
        muted = p.muted,
        rule = p.rule,
        code = p.code,
        fill = p.fill,
        folio = p.folio.unwrap_or(p.muted),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(hex: &str) -> f64 {
        let hex = hex.strip_prefix('#').unwrap();
        assert_eq!(hex.len(), 6);
        let channel = |start| {
            let c = u8::from_str_radix(&hex[start..start + 2], 16).unwrap() as f64 / 255.0;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(0) + 0.7152 * channel(2) + 0.0722 * channel(4)
    }

    #[test]
    fn all_text_colors_have_reading_contrast_on_page_and_code() {
        use PdfTheme::*;
        for theme in [Paper, Sepia, Sage, Dusk, Night] {
            let p = palette(theme);
            for surface in [p.fill, p.code] {
                for text in [p.ink, p.muted, p.accent] {
                    let (a, b) = (luminance(surface), luminance(text));
                    let ratio = (a.max(b) + 0.05) / (a.min(b) + 0.05);
                    let minimum = if text == p.ink { 7.0 } else { 4.5 };
                    assert!(
                        ratio >= minimum,
                        "{theme:?}: {text} on {surface} is {ratio:.2}:1"
                    );
                }
            }
        }
    }
}
