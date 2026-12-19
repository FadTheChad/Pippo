//! AI study notes for book sections: unit selection, chunking and streaming.

use futures::StreamExt;
use rig::agent::{AgentBuilder, MultiTurnStreamItem};
use rig::streaming::{Item, StreamEvent as Rig};
use tauri::ipc::Channel;
use toasty::Db;

use super::provider::{self, Connection};
use crate::db::models::BookSection;
use crate::db::repo;
use crate::error::{AppError, AppResult};
use crate::runs::{self, CancelFlag, Completion, NoteEvent};

/// Text longer than this is sent in several parts, split between paragraphs.
pub const PART_MAX_CHARS: usize = 60_000;

/// One heading in the note: a section plus its children's text.
#[derive(Debug, Clone, PartialEq)]
pub struct Unit {
    pub section_id: String,
    pub title: String,
    pub text: String,
}

/// Units for `selected` (empty = whole book = every chapter), in reading
/// order. A child whose parent is also selected is covered by the parent.
pub fn select_units(sections: &[BookSection], selected: &[String]) -> AppResult<Vec<Unit>> {
    if let Some(missing) = selected
        .iter()
        .find(|id| !sections.iter().any(|s| &s.id == *id))
    {
        return Err(AppError::NotFound(format!("section {missing}")));
    }
    let is_selected = |id: &str| selected.iter().any(|s| s == id);
    let mut picked: Vec<&BookSection> = sections
        .iter()
        .filter(|s| {
            if selected.is_empty() {
                s.depth == 0
            } else {
                is_selected(&s.id) && !s.parent_id.as_deref().is_some_and(is_selected)
            }
        })
        .collect();
    picked.sort_by_key(|s| s.position);
    Ok(picked
        .into_iter()
        .map(|section| {
            let mut children: Vec<&BookSection> = sections
                .iter()
                .filter(|c| c.parent_id.as_deref() == Some(section.id.as_str()))
                .collect();
            children.sort_by_key(|c| c.position);
            let mut text = section.text.trim().to_owned();
            for child in children {
                if !text.is_empty() {
                    text.push_str("\n\n");
                }
                text.push_str(&format!("### {}\n\n{}", child.title, child.text.trim()));
            }
            Unit {
                section_id: section.id.clone(),
                title: section.title.clone(),
                text,
            }
        })
        .collect())
}

/// Splits `text` into parts of at most `max` chars, between paragraphs when
/// possible; a paragraph longer than `max` is cut on char boundaries.
pub fn split_parts(text: &str, max: usize) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut current_chars = 0;
    for paragraph in text.split("\n\n").map(str::trim).filter(|p| !p.is_empty()) {
        let chars = paragraph.chars().count();
        let joined = if current.is_empty() {
            chars
        } else {
            current_chars + 2 + chars
        };
        if joined <= max {
            if !current.is_empty() {
                current.push_str("\n\n");
            }
            current.push_str(paragraph);
            current_chars = joined;
            continue;
        }
        if !current.is_empty() {
            parts.push(std::mem::take(&mut current));
        }
        if chars <= max {
            current = paragraph.to_owned();
            current_chars = chars;
        } else {
            let all: Vec<char> = paragraph.chars().collect();
            let mut chunks = all.chunks(max).map(|c| c.iter().collect::<String>());
            let last = chunks.next_back().unwrap_or_default();
            parts.extend(chunks);
            current_chars = last.chars().count();
            current = last;
        }
    }
    if !current.is_empty() {
        parts.push(current);
    }
    parts
}

/// The section title for one unit, the book title for the whole book,
/// else "{n} sections from {book}".
pub fn note_title(units: &[Unit], whole_book: bool, book_title: &str) -> String {
    match units {
        [unit] => unit.title.clone(),
        _ if whole_book => book_title.to_owned(),
        _ => format!("{} sections from {book_title}", units.len()),
    }
}

fn system_prompt(instructions: Option<&str>) -> String {
    let mut prompt = String::from(
        "You write faithful study notes from book text. Use Markdown. Structure \
         the notes with ### subheadings, one per main idea, in the text's order; \
         use #### only for a clear sub-part of one. Headings are short, \
         descriptive noun phrases (they become the table of contents): no \
         numbering, no bold, no trailing colon, never a bold line instead of a \
         heading. Under each heading use bullet points, **bold** key terms, clear \
         definitions and the examples the text gives. Only use facts from the \
         text; never invent or add outside facts. Write in the same language as \
         the source text. Do not start with the section title as a heading; it is \
         shown separately. Output only the notes. Write math as LaTeX: $...$ inline and \
         $$...$$ on their own lines for display; escape a literal dollar sign as \\$.",
    );
    if let Some(extra) = instructions.map(str::trim).filter(|s| !s.is_empty()) {
        prompt.push_str("\n\nAdditional instructions from the user:\n");
        prompt.push_str(extra);
    }
    prompt
}

fn part_prompt(book_title: &str, unit: &Unit, part: &str, index: usize, total: usize) -> String {
    let which = if total > 1 {
        format!(
            " (part {} of {total}; continue the notes without repeating earlier parts)",
            index + 1
        )
    } else {
        String::new()
    };
    format!(
        "Book: {book_title}\nSection: {}{which}\n\nWrite study notes for this text:\n\n<text>\n{part}\n</text>",
        unit.title
    )
}

pub struct NoteGeneration<'a> {
    pub db: &'a Db,
    pub note_id: &'a str,
    pub connection: &'a Connection,
    pub model: &'a str,
    pub book_title: &'a str,
    pub units: &'a [Unit],
    pub instructions: Option<&'a str>,
    pub part_limit: usize,
    pub skip: usize,
}

/// Markdown to prepend to the next non-empty text delta. Starting another
/// part must not discard a heading that hasn't been written yet.
enum NotePrefix<'a> {
    Unit(Option<&'a str>),
    Part,
    None,
}

impl NotePrefix<'_> {
    fn start_part(&mut self) {
        if matches!(self, Self::None) {
            *self = Self::Part;
        }
    }

    fn text(&mut self, content: &mut String, text: String) -> Option<String> {
        if text.is_empty() {
            return None;
        }
        let delta = match std::mem::replace(self, Self::None) {
            Self::Unit(Some(title)) => {
                let separator = if content.is_empty() { "" } else { "\n\n" };
                format!("{separator}## {title}\n\n{text}")
            }
            Self::Part => format!("\n\n{text}"),
            Self::Unit(None) | Self::None => text,
        };
        content.push_str(&delta);
        Some(delta)
    }
}

// Combine only consecutive deltas that were already ready in this poll. A slow
// stream never waits for a timer, and switches from reasoning to text keep order.
fn forward_batch<E: std::fmt::Display>(
    batch: impl IntoIterator<Item = Result<Option<NoteEvent>, E>>,
    mut emit: impl FnMut(NoteEvent) -> AppResult<()>,
) -> AppResult<()> {
    let mut pending = None;
    for item in batch {
        let event = match item {
            Ok(Some(event)) => event,
            Ok(None) => continue,
            Err(error) => {
                if let Some(delta) = pending.take() {
                    emit(delta)?;
                }
                return Err(AppError::Provider(error.to_string()));
            }
        };
        match (&mut pending, &event) {
            (Some(NoteEvent::TextDelta { text }), NoteEvent::TextDelta { text: next })
            | (
                Some(NoteEvent::ReasoningDelta { text }),
                NoteEvent::ReasoningDelta { text: next },
            ) => text.push_str(next),
            _ => {
                if let Some(previous) = pending.replace(event) {
                    emit(previous)?;
                }
            }
        }
    }
    if let Some(delta) = pending {
        emit(delta)?;
    }
    Ok(())
}

/// Checkpoint each completed part; only the final write stores the full document.
pub async fn generate(
    job: NoteGeneration<'_>,
    cancel: &CancelFlag,
    channel: &Channel<NoteEvent>,
    content: &mut String,
) -> AppResult<Completion> {
    let NoteGeneration {
        db,
        note_id,
        connection,
        model,
        book_title,
        units,
        instructions,
        part_limit,
        skip,
    } = job;
    let mut position = 0;
    let agent = AgentBuilder::new(provider::connect(connection, model)?)
        .preamble(system_prompt(instructions))
        .build();
    let total = units.len() as u32;
    for (index, unit) in units.iter().enumerate() {
        if cancel.is_cancelled() {
            return Ok(Completion::Cancelled);
        }
        send(
            channel,
            NoteEvent::SectionStarted {
                section_id: unit.section_id.clone(),
                title: unit.title.clone(),
                index: index as u32,
                total,
            },
        )?;
        let mut prefix = NotePrefix::Unit((units.len() > 1).then_some(unit.title.as_str()));

        let parts = split_parts(&unit.text, part_limit);
        for (i, part) in parts.iter().enumerate() {
            if position < skip {
                position += 1;
                prefix = NotePrefix::None;
                continue;
            }
            let before = content.len();
            if cancel.is_cancelled() {
                return Ok(Completion::Cancelled);
            }
            prefix.start_part();
            let prompt = part_prompt(book_title, unit, part, i, parts.len());
            let batches = agent
                .prompt(prompt)
                .stream()
                .ready_chunks(32)
                .map(Ok::<_, std::convert::Infallible>);
            let outcome = runs::consume(cancel, batches, |items| {
                let deltas = items.into_iter().map(|item| {
                    item.map_err(|error| error.to_string()).map(|item| {
                        let MultiTurnStreamItem::StreamAssistantItem(Item::Event(event)) = item
                        else {
                            return None;
                        };
                        match event {
                            Rig::Text { text, .. } => prefix
                                .text(content, text)
                                .map(|text| NoteEvent::TextDelta { text }),
                            Rig::Reasoning { text, .. } if !text.is_empty() => {
                                Some(NoteEvent::ReasoningDelta { text })
                            }
                            _ => None,
                        }
                    })
                });
                forward_batch(deltas, |event| send(channel, event))
            })
            .await?;
            if outcome == Completion::Cancelled {
                return Ok(outcome);
            }
            if content[before..].trim().is_empty() {
                return Err(AppError::Provider("No text received. Try again.".into()));
            }
            repo::checkpoint(db, note_id, position as i64, &content[before..]).await?;
            position += 1;
        }
    }
    if content.trim().is_empty() {
        return Err(AppError::Invalid(
            "No readable text in this selection.".into(),
        ));
    }
    Ok(Completion::Done)
}

fn send(channel: &Channel<NoteEvent>, event: NoteEvent) -> AppResult<()> {
    channel.send(event).map_err(|_| AppError::ChannelClosed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coalesces_ready_deltas_in_order_before_reporting_failure() {
        let text = |s: &str| Ok(Some(NoteEvent::TextDelta { text: s.into() }));
        let mut events = Vec::new();
        let result = forward_batch(
            [
                Ok(Some(NoteEvent::ReasoningDelta { text: "why".into() })),
                text("c"),
                Ok(None),
                text("afé"),
                Err("offline"),
            ],
            |event| {
                events.push(event);
                Ok(())
            },
        );
        assert!(matches!(result, Err(AppError::Provider(_))));
        assert!(
            matches!(events.as_slice(),[NoteEvent::ReasoningDelta{text:reason},NoteEvent::TextDelta{text}] if reason=="why" && text=="café")
        );
    }

    #[test]
    fn single_unit_emits_only_text_and_lazy_part_breaks() {
        let mut content = String::new();
        let mut prefix = NotePrefix::Unit(None);
        prefix.start_part();
        assert_eq!(prefix.text(&mut content, String::new()), None);
        assert!(content.is_empty());
        prefix.start_part();
        assert_eq!(prefix.text(&mut content, "a".into()).as_deref(), Some("a"));
        assert_eq!(prefix.text(&mut content, "b".into()).as_deref(), Some("b"));
        prefix.start_part();
        assert_eq!(prefix.text(&mut content, String::new()), None);
        assert_eq!(content, "ab");
        prefix.start_part();
        assert_eq!(
            prefix.text(&mut content, "c".into()).as_deref(),
            Some("\n\nc")
        );
        assert_eq!(content, "ab\n\nc");
    }

    #[test]
    fn multi_unit_headings_arrive_with_their_first_text() {
        let mut content = String::new();
        for (title, text, expected) in [
            ("A", "one", Some("## A\n\none")),
            ("Empty", "", None),
            ("B", "two", Some("\n\n## B\n\ntwo")),
        ] {
            let mut prefix = NotePrefix::Unit(Some(title));
            prefix.start_part();
            assert_eq!(prefix.text(&mut content, String::new()), None);
            prefix.start_part();
            assert_eq!(prefix.text(&mut content, text.into()).as_deref(), expected);
        }
        assert_eq!(content, "## A\n\none\n\n## B\n\ntwo");
    }

    fn section(id: &str, parent: Option<&str>, position: i64, text: &str) -> BookSection {
        BookSection {
            id: id.into(),
            book_id: "b".into(),
            parent_id: parent.map(Into::into),
            position,
            depth: i64::from(parent.is_some()),
            title: id.to_uppercase(),
            start_page: 1,
            end_page: 1,
            text: text.into(),
            char_count: text.chars().count() as i64,
            page_starts: None,
        }
    }

    fn book() -> Vec<BookSection> {
        vec![
            section("c1", None, 0, "intro"),
            section("c1a", Some("c1"), 1, "alpha"),
            section("c1b", Some("c1"), 2, "beta"),
            section("c2", None, 3, "two"),
        ]
    }

    fn ids(units: &[Unit]) -> Vec<&str> {
        units.iter().map(|u| u.section_id.as_str()).collect()
    }

    #[test]
    fn whole_book_is_every_chapter_with_children() {
        let units = select_units(&book(), &[]).unwrap();
        assert_eq!(ids(&units), ["c1", "c2"]);
        assert_eq!(
            units[0].text,
            "intro\n\n### C1A\n\nalpha\n\n### C1B\n\nbeta"
        );
    }

    #[test]
    fn selected_parent_collapses_its_children() {
        let pick = |s: &[&str]| s.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let units = select_units(&book(), &pick(&["c2", "c1b", "c1"])).unwrap();
        assert_eq!(ids(&units), ["c1", "c2"]);
        let units = select_units(&book(), &pick(&["c1b"])).unwrap();
        assert_eq!(ids(&units), ["c1b"]);
        assert_eq!(units[0].text, "beta");
        assert!(matches!(
            select_units(&book(), &pick(&["nope"])),
            Err(AppError::NotFound(_))
        ));
    }

    #[test]
    fn splits_between_paragraphs_and_cuts_long_ones_on_chars() {
        assert_eq!(
            split_parts("aaa\n\nbbb\n\n\n\nccc", 8),
            ["aaa\n\nbbb", "ccc"]
        );
        assert_eq!(split_parts("ab\n\néééééé", 4), ["ab", "éééé", "éé"]);
        assert!(split_parts("  \n\n ", 10).is_empty());
        let text = "x".repeat(PART_MAX_CHARS - 10) + "\n\n" + &"y".repeat(20);
        assert_eq!(split_parts(&text, PART_MAX_CHARS).len(), 2);
    }

    #[test]
    fn titles_notes_by_selection() {
        let unit = |t: &str| Unit {
            section_id: t.into(),
            title: t.into(),
            text: String::new(),
        };
        assert_eq!(note_title(&[unit("Ch 1")], false, "Book"), "Ch 1");
        assert_eq!(note_title(&[unit("a"), unit("b")], true, "Book"), "Book");
        assert_eq!(
            note_title(&[unit("a"), unit("b")], false, "Book"),
            "2 sections from Book"
        );
    }
}
