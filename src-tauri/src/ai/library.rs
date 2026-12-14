//! Read-only chat tools over the imported book library.

use rig::agent::AgentBuilder;
use rig::tool::{Tool, ToolContext};
use serde::Deserialize;
use serde_json::{json, Value};
use toasty::Db;

use crate::db::repo;
use crate::error::{AppError, AppResult};

const READ_MAX_CHARS: usize = 20_000;
const SEARCH_LIMIT: usize = 10;
const SNIPPET_BEFORE_CHARS: usize = 80;
const SNIPPET_AFTER_CHARS: usize = 160;

pub fn add_tools(builder: AgentBuilder, db: Db) -> AgentBuilder {
    builder
        .tool(ListBooks { db: db.clone() })
        .tool(BookOutline { db: db.clone() })
        .tool(ReadSection { db: db.clone() })
        .tool(SearchBooks { db })
}

#[derive(Deserialize)]
struct NoArgs {}

#[derive(Deserialize)]
struct BookArgs {
    book_id: String,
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
    db: Db,
}

impl Tool for ListBooks {
    const NAME: &'static str = "list_books";
    type Args = NoArgs;
    type Output = Value;
    type Error = AppError;

    fn description(&self) -> String {
        "List the books in the user's library. Use their ids with book_outline or search_books."
            .into()
    }

    fn parameters(&self) -> Value {
        json!({"type": "object", "properties": {}, "additionalProperties": false})
    }

    async fn call(&self, _: &mut ToolContext, _: Self::Args) -> AppResult<Self::Output> {
        let books = repo::list_books(&self.db).await?;
        Ok(json!(books
            .into_iter()
            .map(|book| json!({
                "id": book.id,
                "title": book.title,
                "author": book.author,
                "pageCount": book.page_count,
            }))
            .collect::<Vec<_>>()))
    }
}

struct BookOutline {
    db: Db,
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
            "properties": {"book_id": {"type": "string", "description": "Book id from list_books"}},
            "required": ["book_id"],
            "additionalProperties": false
        })
    }

    async fn call(&self, _: &mut ToolContext, args: Self::Args) -> AppResult<Self::Output> {
        let book = repo::get_book(&self.db, &args.book_id).await?;
        let sections = repo::section_outline(&self.db, &args.book_id).await?;
        Ok(json!({
            "bookId": book.id,
            "title": book.title,
            "sections": sections.into_iter().map(|section| json!({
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
    db: Db,
}

impl Tool for ReadSection {
    const NAME: &'static str = "read_section";
    type Args = ReadSectionArgs;
    type Output = Value;
    type Error = AppError;

    fn description(&self) -> String {
        "Read up to 20,000 characters of one section. Pass next_offset as offset to continue."
            .into()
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
        let offset = args.offset.unwrap_or(0);
        let text = if section.depth == 0 {
            super::notes::select_units(
                &repo::list_sections(&self.db, &section.book_id).await?,
                std::slice::from_ref(&section.id),
            )?
            .remove(0)
            .text
        } else {
            section.text
        };
        let chunk = read_chunk(&text, offset, READ_MAX_CHARS)?;
        Ok(json!({
            "sectionId": section.id,
            "bookId": section.book_id,
            "title": section.title,
            "startPage": section.start_page,
            "endPage": section.end_page,
            "offset": offset,
            "text": chunk.text,
            "nextOffset": chunk.next_offset,
        }))
    }
}

struct SearchBooks {
    db: Db,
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
        let sections =
            repo::search_sections(&self.db, query, args.book_id.as_deref(), SEARCH_LIMIT).await?;
        Ok(json!(sections
            .into_iter()
            .filter_map(|section| {
                search_snippet(&section.text, query).map(|snippet| {
                    json!({
                        "sectionId": section.id,
                        "bookId": section.book_id,
                        "title": section.title,
                        "startPage": section.start_page,
                        "endPage": section.end_page,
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

fn search_snippet(text: &str, query: &str) -> Option<String> {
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
    Some(snippet)
}

#[cfg(test)]
mod tests {
    use super::*;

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
