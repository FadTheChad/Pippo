//! Read-only chat tools over the imported book library.

use rig::agent::AgentBuilder;
use rig::tool::{Tool, ToolContext};
use serde::Deserialize;
use serde_json::{json, Value};
use specta::Type;
use toasty::Db;

use crate::db::repo;
use crate::error::{AppError, AppResult};

const READ_MAX_CHARS: usize = 20_000;
const SEARCH_LIMIT: usize = 10;
const SNIPPET_BEFORE_CHARS: usize = 80;
const SNIPPET_AFTER_CHARS: usize = 160;

/// Shared by all tools in a run; later calls cannot silently exceed the space
/// reserved for sources in the next provider turn.
#[derive(Clone)]
struct ToolBudget(std::sync::Arc<std::sync::atomic::AtomicUsize>);
impl ToolBudget {
    fn new(bytes: usize) -> Self {
        Self(std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(
            bytes,
        )))
    }
    fn deliver(&self, value: Value) -> AppResult<Value> {
        use std::sync::atomic::Ordering::Relaxed;
        let cost = value.to_string().len() + 32;
        self.0
            .fetch_update(Relaxed, Relaxed, |left| left.checked_sub(cost))
            .map_err(|_| {
                AppError::Invalid(
                    "Source budget reached. Answer from the available passages.".into(),
                )
            })?;
        Ok(value)
    }
}

#[derive(Clone, Debug, Deserialize, Type, PartialEq)]
#[serde(tag = "mode", rename_all = "camelCase")]
pub enum LibraryScope {
    Off,
    All,
    Selected { books: Vec<String> },
}
impl LibraryScope {
    pub fn allows(&self, id: &str) -> bool {
        match self {
            Self::Off => false,
            Self::All => true,
            Self::Selected { books } => books.iter().any(|b| b == id),
        }
    }
    fn check(&self, id: &str) -> AppResult<()> {
        if self.allows(id) {
            Ok(())
        } else {
            Err(AppError::Invalid(
                "Book is outside this chat’s library selection.".into(),
            ))
        }
    }
}

pub fn add_tools(builder: AgentBuilder, db: Db, scope: LibraryScope, limit: usize) -> AgentBuilder {
    let budget = ToolBudget::new(limit);
    builder
        .tool(ListBooks {
            budget: budget.clone(),
            db: db.clone(),
            scope: scope.clone(),
        })
        .tool(BookOutline {
            budget: budget.clone(),
            db: db.clone(),
            scope: scope.clone(),
        })
        .tool(ReadSection {
            budget: budget.clone(),
            db: db.clone(),
            scope: scope.clone(),
            limit: (limit.saturating_sub(256) / 4).clamp(1, READ_MAX_CHARS),
        })
        .tool(SearchBooks { db, scope, budget })
}

#[derive(Deserialize)]
struct ListArgs {
    offset: Option<usize>,
}

#[derive(Deserialize)]
struct BookArgs {
    book_id: String,
    offset: Option<usize>,
}

#[derive(Deserialize)]
struct ReadSectionArgs {
    section_id: String,
    offset: Option<usize>,
}

#[derive(Deserialize)]
struct SearchArgs {
    query: String,
    book_id: Option<String>,
}

struct ListBooks {
    budget: ToolBudget,
    db: Db,
    scope: LibraryScope,
}

impl Tool for ListBooks {
    const NAME: &'static str = "list_books";
    type Args = ListArgs;
    type Output = Value;
    type Error = AppError;

    fn description(&self) -> String {
        "List the books in the user's library. Use their ids with book_outline or search_books."
            .into()
    }

    fn parameters(&self) -> Value {
        json!({"type": "object", "properties": {"offset":{"type":"integer","minimum":0}}, "additionalProperties": false})
    }

    async fn call(&self, _: &mut ToolContext, args: Self::Args) -> AppResult<Self::Output> {
        let books = repo::list_books(&self.db).await?;
        let visible = books
            .into_iter()
            .filter(|b| self.scope.allows(&b.id))
            .collect::<Vec<_>>();
        let offset = args.offset.unwrap_or(0);
        let count = visible.len();
        self.budget.deliver(json!({"nextOffset":(count.saturating_sub(offset)>8).then(||offset+8),"books":visible.into_iter().skip(offset).take(8).map(|book| json!({
                "id": book.id,
                "title": book.title,
                "author": book.author,
                "pageCount": book.page_count,
            }))
            .collect::<Vec<_>>()}))
    }
}

struct BookOutline {
    budget: ToolBudget,
    db: Db,
    scope: LibraryScope,
}

impl Tool for BookOutline {
    const NAME: &'static str = "book_outline";
    type Args = BookArgs;
    type Output = Value;
    type Error = AppError;

    fn description(&self) -> String {
        "Get a book's section ids, hierarchy, titles and page ranges.".into()
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {"book_id": {"type": "string", "description": "Book id from list_books"},"offset":{"type":"integer","minimum":0}},
            "required": ["book_id"],
            "additionalProperties": false
        })
    }

    async fn call(&self, _: &mut ToolContext, args: Self::Args) -> AppResult<Self::Output> {
        self.scope.check(&args.book_id)?;
        let book = repo::get_book(&self.db, &args.book_id).await?;
        let sections = repo::section_outline(&self.db, &args.book_id).await?;
        let offset = args.offset.unwrap_or(0);
        self.budget.deliver(json!({
            "bookId": book.id,
            "title": book.title,
            "nextOffset":(sections.len().saturating_sub(offset)>8).then(||offset+8),
            "sections": sections.into_iter().skip(offset).take(8).map(|section| json!({
                "id": section.0,
                "parentId": section.1,
                "depth": section.3,
                "title": section.4,
                "startPage": section.5,
                "endPage": section.6,
            })).collect::<Vec<_>>()
        }))
    }
}

struct ReadSection {
    budget: ToolBudget,
    db: Db,
    scope: LibraryScope,
    limit: usize,
}

impl Tool for ReadSection {
    const NAME: &'static str = "read_section";
    type Args = ReadSectionArgs;
    type Output = Value;
    type Error = AppError;

    fn description(&self) -> String {
        format!(
            "Read up to {} characters of one section. Pass nextOffset as offset to continue.",
            self.limit
        )
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "section_id": {"type": "string", "description": "Section id from book_outline or search_books"},
                "offset": {"type": "integer", "minimum": 0, "description": "Zero-based character offset; omit for the beginning"}
            },
            "required": ["section_id"],
            "additionalProperties": false
        })
    }

    async fn call(&self, _: &mut ToolContext, args: Self::Args) -> AppResult<Self::Output> {
        let section = repo::get_section(&self.db, &args.section_id).await?;
        self.scope.check(&section.book_id)?;
        let offset = args.offset.unwrap_or(0);
        let mut spans = section.page_starts.map(|v| v.0).unwrap_or_default();
        let mut text = section.text;
        if section.depth == 0 {
            for child in repo::child_sections(&self.db, &section.book_id, &section.id).await? {
                if child.text.is_empty() {
                    continue;
                }
                if !text.is_empty() {
                    text.push_str("\n\n");
                }
                if let Some(map) = child.page_starts {
                    spans.extend(map.0.iter().map(|(at, page)| (at + text.len(), *page)));
                }
                text.push_str(&child.text);
            }
        }
        let chunk = read_chunk(&text, offset, self.limit)?;
        let at = char_boundary(&text, offset).unwrap_or(0);
        let (first, last) = page_range(
            &spans,
            at,
            at + chunk.text.len(),
            (section.start_page, section.end_page),
        );
        self.budget.deliver(json!({
            "sectionId": section.id,
            "bookId": section.book_id,
            "title": section.title,
            "startPage": first,
            "endPage": last,
            "offset": offset,
            "text": chunk.text,
            "nextOffset": chunk.next_offset,
        }))
    }
}

struct SearchBooks {
    budget: ToolBudget,
    db: Db,
    scope: LibraryScope,
}

impl Tool for SearchBooks {
    const NAME: &'static str = "search_books";
    type Args = SearchArgs;
    type Output = Value;
    type Error = AppError;

    fn description(&self) -> String {
        "Find a case-insensitive substring in library sections and return up to 10 contextual snippets.".into()
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "query": {"type": "string", "description": "Literal text to find"},
                "book_id": {"type": "string", "description": "Optional book id; omit to search every book"}
            },
            "required": ["query"],
            "additionalProperties": false
        })
    }

    async fn call(&self, _: &mut ToolContext, args: Self::Args) -> AppResult<Self::Output> {
        let query = args.query.trim();
        if query.is_empty() {
            return Err(AppError::Invalid("search query cannot be empty".into()));
        }
        let sections = if let Some(id) = args.book_id {
            self.scope.check(&id)?;
            repo::search_sections(&self.db, query, Some(&id), SEARCH_LIMIT).await?
        } else {
            match &self.scope {
                LibraryScope::Off => vec![],
                LibraryScope::All => {
                    repo::search_sections(&self.db, query, None, SEARCH_LIMIT).await?
                }
                LibraryScope::Selected { books } => {
                    let mut sections = Vec::new();
                    for id in books {
                        if sections.len() >= SEARCH_LIMIT {
                            break;
                        }
                        sections.extend(
                            repo::search_sections(
                                &self.db,
                                query,
                                Some(id),
                                SEARCH_LIMIT - sections.len(),
                            )
                            .await?,
                        );
                    }
                    sections
                }
            }
        };
        self.budget.deliver(json!(sections
            .into_iter()
            .filter_map(|section| {
                snippet_span(&section.text, query).map(|(snippet, at, end)| {
                    let (first, last) = page_range(
                        section
                            .page_starts
                            .as_ref()
                            .map_or(&[][..], |v| v.0.as_slice()),
                        at,
                        end,
                        (section.start_page, section.end_page),
                    );
                    json!({
                        "sectionId": section.id,
                        "bookId": section.book_id,
                        "title": section.title,
                        "startPage": first,
                        "endPage": last,
                        "snippet": snippet,
                    })
                })
            })
            .collect::<Vec<_>>()))
    }
}

#[derive(Debug, PartialEq)]
struct ReadChunk {
    text: String,
    next_offset: Option<usize>,
}

fn read_chunk(text: &str, offset: usize, max_chars: usize) -> AppResult<ReadChunk> {
    if max_chars == 0 {
        return Err(AppError::Invalid("read size must be positive".into()));
    }
    let start = char_boundary(text, offset)
        .ok_or_else(|| AppError::Invalid("offset is past the end of the section".into()))?;
    let tail = &text[start..];
    let len = tail
        .char_indices()
        .nth(max_chars)
        .map(|(index, _)| index)
        .unwrap_or(tail.len());
    Ok(ReadChunk {
        text: tail[..len].to_owned(),
        next_offset: (len < tail.len()).then_some(offset + max_chars),
    })
}

/// Byte index of a zero-based character offset, including the end boundary.
fn char_boundary(text: &str, offset: usize) -> Option<usize> {
    text.char_indices()
        .map(|(index, _)| index)
        .chain(std::iter::once(text.len()))
        .nth(offset)
}

fn page_range(
    spans: &[(usize, usize)],
    start: usize,
    end: usize,
    fallback: (i64, i64),
) -> (i64, i64) {
    let page = |at| {
        spans
            .partition_point(|(offset, _)| *offset <= at)
            .checked_sub(1)
            .map(|i| spans[i].1 as i64)
    };
    page(start)
        .zip(page(end.saturating_sub(1).max(start)))
        .unwrap_or(fallback)
}

#[cfg(test)]
fn search_snippet(text: &str, query: &str) -> Option<String> {
    snippet_span(text, query).map(|v| v.0)
}
fn snippet_span(text: &str, query: &str) -> Option<(String, usize, usize)> {
    let folded = text.to_lowercase();
    let query_folded = query.to_lowercase();
    let match_byte = folded.find(&query_folded)?;
    let mut bytes = 0;
    let match_char = text
        .chars()
        .take_while(|c| {
            if bytes >= match_byte {
                return false;
            }
            bytes += c.to_lowercase().map(char::len_utf8).sum::<usize>();
            true
        })
        .count();
    let total_chars = text.chars().count();
    let start = match_char.saturating_sub(SNIPPET_BEFORE_CHARS);
    let end = (match_char + query.chars().count() + SNIPPET_AFTER_CHARS).min(total_chars);
    let start_byte = char_boundary(text, start)?;
    let end_byte = char_boundary(text, end)?;
    let mut snippet = String::new();
    if start > 0 {
        snippet.push('…');
    }
    snippet.push_str(&text[start_byte..end_byte]);
    if end < total_chars {
        snippet.push('…');
    }
    Some((
        snippet,
        char_boundary(text, match_char)?,
        char_boundary(text, (match_char + query.chars().count()).min(total_chars))?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selected_scope_filters_books_and_unicode_snippets_retain_match() {
        assert_eq!(
            page_range(&[(0, 1), (12, 3), (24, 4)], 12, 24, (1, 4)),
            (3, 3)
        );
        let scope = LibraryScope::Selected {
            books: vec!["allowed".into()],
        };
        assert!(scope.check("allowed").is_ok());
        assert!(scope.check("other").is_err());
        assert!(search_snippet(&format!("{}x", "İ".repeat(82)), "x")
            .unwrap()
            .ends_with('x'));
    }

    #[test]
    fn section_reads_use_character_offsets_and_boundaries() {
        let text = "aé🦀bcdef";
        assert_eq!(
            read_chunk(text, 1, 2).unwrap(),
            ReadChunk {
                text: "é🦀".into(),
                next_offset: Some(3),
            }
        );
        assert_eq!(
            read_chunk(text, 3, 20).unwrap(),
            ReadChunk {
                text: "bcdef".into(),
                next_offset: None,
            }
        );
        assert_eq!(read_chunk(text, 8, 2).unwrap().text, "");
        assert!(read_chunk(text, 9, 2).is_err());
    }

    #[test]
    fn snippets_are_case_insensitive_and_char_bounded() {
        let text = format!("{}éBorrow Checker🦀{}", "a".repeat(100), "z".repeat(200));
        let snippet = search_snippet(&text, "borrow").unwrap();
        assert!(snippet.starts_with('…'));
        assert!(snippet.ends_with('…'));
        assert!(snippet.contains("éBorrow Checker🦀"));
        assert_eq!(search_snippet("no match", "missing"), None);
    }
}
