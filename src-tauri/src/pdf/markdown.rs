//! Markdown notes → Typst markup body.

use std::borrow::Cow;
use std::fmt::Write as _;

use pulldown_cmark::{Alignment, CodeBlockKind, Event, Options, Parser, Tag, TagEnd};

/// Translate LaTeX's alternate delimiters before CommonMark consumes their backslashes.
fn bracket_math(markdown: &str, options: Options) -> Cow<'_, str> {
    let bytes = markdown.as_bytes();
    if !options.contains(Options::ENABLE_MATH)
        || !(markdown.contains(r"\(") || markdown.contains(r"\["))
    {
        return Cow::Borrowed(markdown);
    }

    let mut result = String::new();
    let mut copied = 0;
    let mut protected_until = 0;
    let mut open = None;
    for (event, span) in Parser::new_ext(markdown, options).into_offset_iter() {
        if span.start < protected_until {
            continue;
        }
        match event {
            Event::Start(
                // Rewriting a reference label can break its lookup. Inline link
                // labels, however, are ordinary prose; their destinations never
                // appear as text events.
                Tag::Link {
                    link_type:
                        pulldown_cmark::LinkType::Reference
                        | pulldown_cmark::LinkType::Collapsed
                        | pulldown_cmark::LinkType::Shortcut
                        | pulldown_cmark::LinkType::Autolink
                        | pulldown_cmark::LinkType::Email,
                    ..
                }
                | Tag::Image { .. }
                | Tag::CodeBlock(_)
                | Tag::HtmlBlock
                | Tag::MetadataBlock(_),
            ) => {
                protected_until = span.end;
                open = None;
            }
            Event::Text(_) => {
                // Escaping ASCII punctuation starts a new text node *at the punctuation*,
                // not its backslash. Work with the original bytes, never decoded text.
                let pos = span.start;
                let Some(&bracket @ (b'(' | b')' | b'[' | b']')) = bytes.get(pos) else {
                    continue;
                };
                let slashes = bytes[..pos]
                    .iter()
                    .rev()
                    .take_while(|&&b| b == b'\\')
                    .count();
                if slashes % 2 == 0 {
                    continue;
                }
                if matches!(bracket, b'(' | b'[') {
                    open = Some((pos - 1, if bracket == b'(' { b')' } else { b']' }));
                } else if let Some((start, closing)) = open.take() {
                    if closing != bracket {
                        continue;
                    }
                    let body = &markdown[start + 2..pos - 1];
                    let trimmed = body.trim_matches(|c: char| c.is_ascii_whitespace());
                    if trimmed.is_empty() {
                        continue;
                    }
                    // Single dollars must touch non-whitespace on the inside; double
                    // dollars keep their original layout, including container prefixes.
                    let (delim, body) = if closing == b')' {
                        ("$", trimmed)
                    } else {
                        ("$$", body)
                    };
                    if copied == 0 {
                        result.reserve(markdown.len());
                    }
                    result.push_str(&markdown[copied..start]);
                    result.push_str(delim);
                    result.push_str(body);
                    result.push_str(delim);
                    copied = pos + 1;
                }
            }
            // Formatting inside the formula (e.g. TeX subscripts parsed as emphasis)
            // is superseded by math on the second parse. Block boundaries never are.
            Event::Start(
                Tag::Emphasis
                | Tag::Strong
                | Tag::Strikethrough
                | Tag::Superscript
                | Tag::Subscript,
            )
            | Event::End(
                pulldown_cmark::TagEnd::Emphasis
                | pulldown_cmark::TagEnd::Strong
                | pulldown_cmark::TagEnd::Strikethrough
                | pulldown_cmark::TagEnd::Superscript
                | pulldown_cmark::TagEnd::Subscript,
            )
            | Event::SoftBreak
            | Event::HardBreak => {}
            _ => open = None,
        }
    }
    if copied == 0 {
        Cow::Borrowed(markdown)
    } else {
        result.push_str(&markdown[copied..]);
        Cow::Owned(result)
    }
}

/// Typst markup for a note body plus what the layout needs to know about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Converted {
    pub body: String,
    /// Headings emitted; the table of contents is skipped below two.
    pub headings: usize,
}

pub fn to_typst(markdown: &str) -> Converted {
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_MATH;
    let markdown = bracket_math(markdown, options);
    let events: Vec<_> = Parser::new_ext(&markdown, options).collect();
    let shallowest = events
        .iter()
        .filter_map(|event| match event {
            Event::Start(Tag::Heading { level, .. }) => Some(*level as usize),
            _ => None,
        })
        .min()
        .unwrap_or(1);

    let mut body = String::with_capacity(markdown.len());
    let mut headings = 0;
    let mut links = Vec::new();
    let mut events = events.into_iter();
    while let Some(event) = events.next() {
        match event {
            Event::Start(tag) => match tag {
                Tag::Heading { level, .. } => {
                    headings += 1;
                    body.push('\n');
                    for _ in 0..(level as usize + 1 - shallowest).min(6) {
                        body.push('=');
                    }
                    body.push(' ');
                }
                Tag::Emphasis | Tag::Image { .. } => body.push_str("#emph["),
                Tag::Strong => body.push_str("#strong["),
                Tag::Strikethrough => body.push_str("#strike["),
                Tag::BlockQuote(_) => body.push_str("#quote(block: true)[\n"),
                Tag::CodeBlock(kind) => {
                    body.push_str("#raw(block: true, ");
                    if let CodeBlockKind::Fenced(info) = kind {
                        if let Some(lang) = info.split_whitespace().next().filter(|lang| {
                            lang.starts_with(|c: char| c.is_ascii_alphabetic())
                                && lang
                                    .bytes()
                                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
                        }) {
                            write!(body, "lang: \"{lang}\", ").unwrap();
                        }
                    }
                    body.push('"');
                    for event in events.by_ref() {
                        match event {
                            Event::Text(chunk) => escape_string(&mut body, &chunk),
                            Event::End(TagEnd::CodeBlock) => break,
                            _ => unreachable!("non-text event in a code block"),
                        }
                    }
                    body.push_str("\")\n\n");
                }
                Tag::List(Some(start)) => write!(body, "\n#enum(start: {start}, ").unwrap(),
                Tag::List(None) => body.push_str("\n#list("),
                Tag::Item | Tag::TableCell => body.push('['),
                Tag::Table(align) => {
                    write!(body, "#table(columns: {}, ", align.len()).unwrap();
                    if align.iter().any(|a| *a != Alignment::None) {
                        body.push_str("align: (");
                        for a in align {
                            body.push_str(match a {
                                Alignment::None => "auto,",
                                Alignment::Left => "left,",
                                Alignment::Center => "center,",
                                Alignment::Right => "right,",
                            });
                        }
                        body.push_str("), ");
                    }
                }
                Tag::TableHead => body.push_str("table.header("),
                Tag::Link {
                    dest_url,
                    link_type,
                    ..
                } => {
                    // CommonMark email autolinks omit the scheme in dest_url.
                    let email = link_type == pulldown_cmark::LinkType::Email;
                    let prefix = if email { "mailto:" } else { "" };
                    let allowed = (email || allowed_url(&dest_url))
                        && !dest_url.chars().any(char::is_control)
                        // Typst's Url rejects strings longer than 8000 bytes.
                        && prefix.len() + dest_url.len() <= 8000;
                    links.push(allowed);
                    if allowed {
                        write!(body, "#link(\"{prefix}").unwrap();
                        escape_string(&mut body, &dest_url);
                        body.push_str("\")[");
                    }
                }
                _ => {} // Paragraphs, rows, HTML containers, disabled extensions.
            },
            Event::End(end) => match end {
                TagEnd::Paragraph | TagEnd::Heading(_) | TagEnd::HtmlBlock => body.push_str("\n\n"),
                TagEnd::BlockQuote(_) => body.push_str("]\n\n"),
                TagEnd::Emphasis | TagEnd::Image | TagEnd::Strong | TagEnd::Strikethrough => {
                    body.push(']')
                }
                TagEnd::Table | TagEnd::List(_) => body.push_str(")\n\n"),
                TagEnd::TableHead => body.push_str("), "),
                TagEnd::Item | TagEnd::TableCell => body.push_str("], "),
                TagEnd::Link if links.pop() == Some(true) => body.push(']'),
                _ => {}
            },
            // Interpolate a *string*, never source markup. This also prevents
            // text adjacent to a generated call from becoming another argument.
            Event::Text(s)
            | Event::Html(s)
            | Event::InlineHtml(s)
            | Event::FootnoteReference(s) => {
                body.push_str("#(\"");
                escape_string(&mut body, &s);
                body.push_str("\")");
            }
            Event::Code(s) => write!(body, "#raw({})", string_literal(&s)).unwrap(),
            Event::InlineMath(s) => body.push_str(&super::math::to_typst(&s, false)),
            Event::DisplayMath(s) => body.push_str(&super::math::to_typst(&s, true)),
            Event::HardBreak => body.push_str("#linebreak()"),
            Event::SoftBreak => body.push(' '),
            Event::Rule => body.push_str("#line(length: 100%)\n\n"),
            Event::TaskListMarker(checked) => body.push_str(if checked { "☑ " } else { "☐ " }),
        }
    }
    Converted { body, headings }
}

fn allowed_url(url: &str) -> bool {
    url.split_once(':').is_some_and(|(scheme, _)| {
        ["http", "https", "mailto"]
            .iter()
            .any(|s| scheme.eq_ignore_ascii_case(s))
    })
}

pub(super) fn string_literal(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    escape_string(&mut out, text);
    out.push('"');
    out
}

fn escape_string(out: &mut String, text: &str) {
    for c in text.chars() {
        match c {
            '\\' => out.push_str(r"\\"),
            '"' => out.push_str(r#"\""#),
            '\n' => out.push_str(r"\n"),
            '\r' => out.push_str(r"\r"),
            '\t' => out.push_str(r"\t"),
            c if c.is_control() => write!(out, "\\u{{{:x}}}", c as u32).unwrap(),
            c => out.push(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(md: &str) -> String {
        let source = to_typst(md).body;
        let tree = typst::syntax::parse(&source);
        let (errors, _) = tree.errors_and_warnings();
        assert!(errors.is_empty(), "{source}\n{errors:?}");
        source
    }

    #[test]
    fn headings_and_paragraphs() {
        let note = "#### Subsection\n\nFirst.\n\nSecond.\n\n### Section\n\n###### Deep";
        assert_eq!(to_typst(note).headings, 3);
        let body = render(note);
        assert!(body.contains("\n== #(\"Subsection\")"));
        assert!(body.contains("\n= #(\"Section\")"));
        assert!(body.contains("\n==== #(\"Deep\")"));
        assert!(body.contains("#(\"First.\")\n\n#(\"Second.\")"));
    }

    #[test]
    fn inline_formatting_quotes_rules_and_breaks() {
        let body = render("> **bold**, *italic*, ~~gone~~\n> soft  \n> hard\n\n---");
        for tag in [
            "#quote(block: true)[",
            "#strong[",
            "#emph[",
            "#strike[",
            " #(\"soft\")#linebreak()",
            "#line(length: 100%)",
        ] {
            assert!(body.contains(tag), "{body}");
        }
    }

    #[test]
    fn lists_keep_nesting_and_code() {
        let body = render(
            "3. parent\n   - [x] done\n   - [ ] open\n\n     ```rust\n     fn main() {}\n     ```",
        );
        assert!(
            body.contains("#enum(start: 3, [#(\"parent\")\n#list([☑ "),
            "{body}"
        );
        assert!(body.contains("☐ "));
        assert!(body.contains("#raw(block: true, lang: \"rust\", \"fn main() {}\\n\")"));
    }

    #[test]
    fn code_preserves_delimiters_and_rejects_unsafe_lang() {
        let body = render("`` `x` ``\n\n    a\\b\n\n~~~bad:)\n\"```\"\n~~~");
        assert!(body.contains("#raw(\"`x`\")"));
        assert!(body.contains(r#"#raw(block: true, "a\\b\n")"#));
        assert!(body.contains(r#"#raw(block: true, "\"```\"\n")"#));
        assert!(!body.contains("lang:"));
    }

    #[test]
    fn table_header_and_alignments() {
        let body = render("| A | B | C | D |\n|:-|:-:|-:|-|\n|1|2|3|4|");
        assert!(
            body.contains(
                "#table(columns: 4, align: (left,center,right,auto,), table.header([#(\"A\")]"
            ),
            "{body}"
        );
        assert!(body.contains("), [#(\"1\")],"));
    }

    #[test]
    fn links_images_html() {
        let body = render("[ok](HTTPS://example.org) <mailto:a@b.co> [no](file:///c) ![alt](x.png) <i>x</i>\n\n<div>#import</div>");
        assert!(body.contains("#link(\"HTTPS://example.org\")["));
        assert!(body.contains("#link(\"mailto:a@b.co\")["));
        assert!(!body.contains("file:") && !body.contains("x.png"));
        assert!(body.contains("#emph[#(\"alt\")]"));
        assert!(body.contains("#(\"<i>\")") && body.contains("#(\"<div>#import</div>"));
    }

    #[test]
    fn arbitrary_markup_is_only_data() {
        let text = "\\ # $ * _ ` < > @ = - + / [ ] ~ \" 1. #let #import";
        assert_eq!(
            string_literal(text),
            r#""\\ # $ * _ ` < > @ = - + / [ ] ~ \" 1. #let #import""#
        );
        let body = render(r##"#let x = ") #import "evil" // ] $ \\"##);
        let tree = typst::syntax::parse(&body);
        fn visit(node: &typst::syntax::SyntaxNode) {
            use typst::syntax::SyntaxKind::*;
            assert!(!matches!(
                node.kind(),
                LetBinding | ModuleImport | LineComment
            ));
            node.children().for_each(visit);
        }
        visit(&tree);
    }

    #[test]
    fn compiles_mixed_note_without_external_assets() {
        let note =
            concat!("## Intro\n\n> **First**, `x` and <reader@example.org>.\n\n",
            "3. List\n   - [ ] Nested\n\n     ```rust\n     println!(\"#import\");\n     ```\n\n",
            "|Column|Value|\n|---|---:|\n|*Text*|42|\n\n",
            "---\n\n![alt](ignore-me.png) <b>literal</b> #let ]\n");
        let body = render(note);
        assert!(body.contains("#link(\"mailto:reader@example.org\")["));
        super::super::compile(body).unwrap();
    }

    #[test]
    fn math_delimiters_outside_code() {
        let body = render(r"$x$ $$y$$ \(z\) \[w\] `\(raw\)`");
        for expected in ["$x$", "$ y $", "$z$", "$ w $", r#"#raw("\\(raw\\)")"#] {
            assert!(body.contains(expected), "{body}");
        }
    }
}

#[cfg(test)]
mod bracket_math_tests {
    use super::{bracket_math, Cow, Options};
    use pulldown_cmark::{Event, Parser};

    #[test]
    fn formulas_reach_parser_as_math() {
        let options = Options::ENABLE_MATH;
        let source = "α \\( \\frac{a_i}{b} \\) and\n\\[\nx = y\n\\]";
        let converted = bracket_math(source, options);
        let math: Vec<_> = Parser::new_ext(&converted, options)
            .filter_map(|e| match e {
                Event::InlineMath(s) => Some((false, s.into_string())),
                Event::DisplayMath(s) => Some((true, s.into_string())),
                _ => None,
            })
            .collect();
        assert_eq!(
            math,
            [(false, r"\frac{a_i}{b}".into()), (true, "\nx = y\n".into())]
        );
    }

    #[test]
    fn leaves_protected_syntax_and_unmatched_pairs_intact() {
        let source = concat!(
            "    \\(indented\\)\n\n> ~~~tex\n> \\[fenced\\]\n> ~~~\n\n",
            r#"`` ` \(code\) `` $\(math\)$ $$\[also math\]$$ [label](url\(x\) "\[title\]")"#,
            "\n\n",
            r#"![\[alt\]](image) <a title="\(attr\)"> <https://example.org/\(x\)>"#,
            "\n\n",
            r#"[ref]: /url\(x\) "\[title\]""#,
            "\n\n",
            r"\\(escaped\\) \(bad\] \(before `code` after\) \[unclosed",
            "\n\n",
            r"end\]"
        );
        assert!(matches!(
            bracket_math(source, Options::ENABLE_MATH),
            Cow::Borrowed(_)
        ));
    }

    #[test]
    fn converts_only_unescaped_delimiters_in_prose() {
        let source = r"**\(x\)** and \\\(y\), `\[z\]` then \(a\\)b\) [\(label\)](url\(x\))";
        assert_eq!(
            bracket_math(source, Options::ENABLE_MATH),
            r"**$x$** and \\$y$, `\[z\]` then $a\\)b$ [$label$](url\(x\))"
        );
        assert!(matches!(
            bracket_math(source, Options::empty()),
            Cow::Borrowed(_)
        ));
    }
}
