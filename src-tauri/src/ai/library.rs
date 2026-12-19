//! Read-only chat tools over the imported book library.

use rig::agent::AgentBuilder;
use rig::tool::{Tool, ToolContext};
use serde::Deserialize;
use serde_json::{json, Value};
use specta::Type;
use toasty::Db;

use crate::db::{models::BookSection, repo};
use crate::error::{AppError, AppResult};

const READ_MAX_CHARS: usize = 20_000;
const SEARCH_LIMIT: usize = 10;
pub(super) const LIST_LIMIT: usize = 8;
const SNIPPET_BEFORE_CHARS: usize = 80;
const SNIPPET_AFTER_CHARS: usize = 160;

/// Shared by all tools in a run; later calls cannot silently exceed the space
/// reserved for sources in the next provider turn.
#[derive(Clone)]
pub(crate) struct ToolBudget {
    left: std::sync::Arc<std::sync::Mutex<usize>>,
    reserve: usize,
}

// Estimate two serialized bytes per token for source code. This is deliberately
// below typical English/code density and includes JSON escaping and metadata.
pub(crate) fn project_output_bytes(tokens: usize) -> usize {
    tokens.saturating_mul(2)
}

fn exhausted() -> AppError {
    AppError::Invalid("No room for another tool result in this turn. Use what you already read. If more is needed, continue in a new turn with a narrower search or read.".into())
}

impl ToolBudget {
    pub(crate) fn new(bytes: usize) -> Self {
        Self {
            left: std::sync::Arc::new(std::sync::Mutex::new(bytes)),
            reserve: 0,
        }
    }

    // All readers share the reduced ceiling. A review can spend the reserve
    // and any unused bytes, but cannot exceed the original run budget.
    pub(super) fn reserve_review(mut self) -> Self {
        self.reserve = 256;
        self
    }

    pub(super) fn receipt(&self, value: Value) -> AppResult<Value> {
        self.fit_with_reserve(0, |_| Ok(value)).map_err(|_| AppError::Invalid(
            "Not enough tool budget left to request approval. No change was proposed. Start a new turn and use a smaller project_read limit.".into()
        ))
    }

    // Parallel calls share a run. Only hold the lock for fitting and debiting
    // the result, never across database access or an await.
    pub(crate) fn fit(&self, build: impl FnOnce(usize) -> AppResult<Value>) -> AppResult<Value> {
        self.fit_with_reserve(self.reserve, build)
    }

    fn fit_with_reserve(
        &self,
        reserve: usize,
        build: impl FnOnce(usize) -> AppResult<Value>,
    ) -> AppResult<Value> {
        let mut left = self.left.lock().unwrap();
        let available = left.checked_sub(32 + reserve).ok_or_else(exhausted)?;
        let value = build(available)?;
        *left = reserve
            + available
                .checked_sub(value.to_string().len())
                .ok_or_else(exhausted)?;
        Ok(value)
    }

    /// For lists keep a contiguous prefix so nextOffset never skips an item.
    /// Search can still use a smaller, later match if a large one won't fit.
    pub(crate) fn rows(
        &self,
        mut result: Value,
        key: &str,
        offset: Option<usize>,
        mut rows: impl Iterator<Item = Value>,
    ) -> AppResult<Value> {
        self.fit(|bytes| {
            let mut items = Vec::new();
            let mut used = 0;
            let limit = if offset.is_some() {
                LIST_LIMIT
            } else {
                SEARCH_LIMIT
            };
            result[key] = json!([]);
            result["truncated"] = json!(false);
            let mut skipped = false;
            let mut row = rows.next();
            while let Some(item) = row {
                if items.len() == limit {
                    skipped = true;
                    break;
                }
                row = rows.next();
                let more = skipped || row.is_some();
                result["truncated"] = json!(more);
                if let Some(start) = offset {
                    result["nextOffset"] = json!(more.then(|| start + items.len() + 1));
                }
                let cost = item.to_string().len() + usize::from(!items.is_empty());
                if used + cost + result.to_string().len() > bytes {
                    skipped = true;
                    if offset.is_some() {
                        break;
                    }
                    continue;
                }
                used += cost;
                items.push(item);
            }
            if skipped && items.is_empty() {
                return Err(exhausted());
            }
            result["truncated"] = json!(skipped);
            if let Some(start) = offset {
                result["nextOffset"] = json!(skipped.then(|| start + items.len()));
            }
            result[key] = Value::Array(items);
            Ok(result)
        })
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
    pub(crate) async fn has_books(&self, db: &Db) -> AppResult<bool> {
        match self {
            Self::Off => Ok(false),
            Self::All => repo::has_books(db).await,
            Self::Selected { books } => Ok(!books.is_empty()
                && repo::list_books(db)
                    .await?
                    .iter()
                    .any(|book| self.allows(&book.id))),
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

pub(crate) fn add_tools(
    builder: AgentBuilder,
    db: Db,
    scope: LibraryScope,
    budget: ToolBudget,
) -> AgentBuilder {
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
        let offset = args.offset.unwrap_or(0);
        self.budget.rows(
            json!({}),
            "books",
            Some(offset),
            books
                .into_iter()
                .filter(|b| self.scope.allows(&b.id))
                .skip(offset)
                .map(|book| {
                    json!({
                        "id": book.id,
                        "title": book.title,
                        "author": book.author,
                        "pageCount": book.page_count,
                    })
                }),
        )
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
        self.budget.rows(
            json!({"bookId": book.id, "title": book.title}),
            "sections",
            Some(offset),
            sections.into_iter().skip(offset).map(|section| {
                json!({
                    "id": section.0,
                    "parentId": section.1,
                    "depth": section.3,
                    "title": section.4,
                    "startPage": section.5,
                    "endPage": section.6,
                })
            }),
        )
    }
}

struct ReadSection {
    budget: ToolBudget,
    db: Db,
    scope: LibraryScope,
}

impl Tool for ReadSection {
    const NAME: &'static str = "read_section";
    type Args = ReadSectionArgs;
    type Output = Value;
    type Error = AppError;

    fn description(&self) -> String {
        format!("Read up to {READ_MAX_CHARS} characters of one section. Pass nextOffset as offset to continue.")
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
        let section = section_source(&self.db, &self.scope, &args.section_id).await?;
        let offset = args.offset.unwrap_or(0);
        self.budget
            .fit(|bytes| read_result(&section, offset, bytes))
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
        // One extra match distinguishes a complete result from a capped one.
        let limit = SEARCH_LIMIT + 1;
        let sections = if let Some(id) = args.book_id {
            self.scope.check(&id)?;
            repo::search_sections(&self.db, query, Some(&id), limit).await?
        } else {
            match &self.scope {
                LibraryScope::Off => vec![],
                LibraryScope::All => repo::search_sections(&self.db, query, None, limit).await?,
                LibraryScope::Selected { books } => {
                    let mut sections = Vec::new();
                    for id in books {
                        if sections.len() >= limit {
                            break;
                        }
                        sections.extend(
                            repo::search_sections(
                                &self.db,
                                query,
                                Some(id),
                                limit - sections.len(),
                            )
                            .await?,
                        );
                    }
                    sections
                }
            }
        };
        let matches = sections.into_iter().filter_map(|section| {
            snippet_span(&section.text, query).map(|(snippet, at, end)| {
                let (first, last) = passage_pages(&section, at, end);
                json!({
                    "sectionId": section.id,
                    "bookId": section.book_id,
                    "title": section.title,
                    "startPage": first,
                    "endPage": last,
                    "snippet": snippet,
                })
            })
        });
        self.budget.rows(json!({}), "matches", None, matches)
    }
}

/// Attachments and read_section use the same text, character offsets and PDF
/// page boundaries, including when the selected chapter has no text of its own.
pub(crate) async fn section_source(
    db: &Db,
    scope: &LibraryScope,
    id: &str,
) -> AppResult<BookSection> {
    let mut section = repo::get_section(db, id).await?;
    scope.check(&section.book_id)?;
    if section.depth == 0 {
        for child in repo::child_sections(db, &section.book_id, &section.id).await? {
            append_child(&mut section, child);
        }
    }
    Ok(section)
}

fn append_child(section: &mut BookSection, child: BookSection) {
    if child.text.is_empty() {
        return;
    }
    if !section.text.is_empty() {
        section.text.push_str("\n\n");
    }
    let base = section.text.len();
    let spans = section
        .page_starts
        .get_or_insert_with(|| toasty::Json(Vec::new()));
    match child.page_starts {
        Some(map) if !map.0.is_empty() => spans
            .0
            .extend(map.0.into_iter().map(|(at, page)| (base + at, page))),
        _ => spans.0.push((base, child.start_page as usize)),
    }
    section.text.push_str(&child.text);
}

pub(crate) fn passage_pages(section: &BookSection, start: usize, end: usize) -> (i64, i64) {
    let spans = section
        .page_starts
        .as_ref()
        .map_or(&[][..], |map| map.0.as_slice());
    let last = if end == section.text.len() {
        section.end_page
    } else {
        section.start_page
    };
    page_range(spans, start, end, (section.start_page, last))
}

fn read_result(section: &BookSection, offset: usize, bytes: usize) -> AppResult<Value> {
    let start = char_boundary(&section.text, offset)
        .ok_or_else(|| AppError::Invalid("offset is past the end of the section".into()))?;
    let tail = &section.text[start..];
    // Reserve the largest possible metadata, then fit escaped JSON, not raw bytes.
    let mut result = json!({
        "sectionId": section.id, "bookId": section.book_id, "title": section.title,
        "startPage": section.end_page, "endPage": section.end_page,
        "offset": offset, "nextOffset": offset + READ_MAX_CHARS,
        "truncated": false, "text": "",
    });
    let (text, chars) = fit_text(tail, bytes.saturating_sub(result.to_string().len()))?;
    let (first, last) = passage_pages(section, start, start + text.len());
    result["startPage"] = json!(first);
    result["endPage"] = json!(last);
    result["text"] = json!(text);
    result["nextOffset"] = json!((text.len() < tail.len()).then_some(offset + chars));
    result["truncated"] = json!(offset > 0 || text.len() < tail.len());
    Ok(result)
}

pub(crate) fn fit_text(tail: &str, mut room: usize) -> AppResult<(&str, usize)> {
    let mut len = 0;
    let mut chars = 0;
    for c in tail.chars().take(READ_MAX_CHARS) {
        let cost = match c {
            '"' | '\\' | '\n' | '\r' | '\t' | '\u{8}' | '\u{c}' => 2,
            '\0'..='\u{1f}' => 6,
            _ => c.len_utf8(),
        };
        if cost > room {
            break;
        }
        room -= cost;
        len += c.len_utf8();
        chars += 1;
    }
    if len == 0 && !tail.is_empty() {
        return Err(exhausted());
    }
    Ok((&tail[..len], chars))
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
    (
        page(start).unwrap_or(fallback.0),
        page(end.saturating_sub(1).max(start)).unwrap_or(fallback.1),
    )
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
        let mut section = sample_section("aé🦀bcdef");
        assert_eq!(read_result(&section, 1, 512).unwrap()["text"], "é🦀bcdef");
        assert_eq!(read_result(&section, 8, 512).unwrap()["text"], "");
        assert!(read_result(&section, 9, 512).is_err());
        section.text = "aé🦀\"\n\0".repeat(500);
        let budget = ToolBudget::new(1650);
        let read = budget.fit(|room| read_result(&section, 1, room)).unwrap();
        let next = read["nextOffset"].as_u64().unwrap() as usize;
        assert_eq!(read["truncated"], true);
        assert_eq!(
            read["text"],
            section
                .text
                .chars()
                .skip(1)
                .take(next - 1)
                .collect::<String>()
        );
        assert!(read.to_string().len() + 32 <= 1650);
        assert!(budget
            .fit(|room| read_result(&section, next, room))
            .is_err());
    }

    fn sample_section(text: &str) -> BookSection {
        BookSection {
            id: "section".into(),
            book_id: "b".into(),
            parent_id: None,
            position: 0,
            depth: 0,
            title: "Chapter".into(),
            start_page: 1,
            end_page: 12,
            text: text.into(),
            char_count: text.chars().count() as i64,
            page_starts: Some(toasty::Json(vec![(0, 1)])),
        }
    }

    #[test]
    fn parent_and_child_offsets_are_byte_based_but_continuation_is_in_characters() {
        let mut parent = sample_section("é");
        let mut child = sample_section("🦀\n\nend");
        child.page_starts = Some(toasty::Json(vec![(0, 5), (6, 8)]));
        append_child(&mut parent, child);
        assert_eq!(passage_pages(&parent, 0, 4), (1, 1));
        assert_eq!(passage_pages(&parent, 0, 8), (1, 5));
        let result = read_result(&parent, 3, 512).unwrap();
        assert_eq!(result["text"], "🦀\n\nend");
        assert_eq!(result["startPage"], 5);
        assert_eq!(result["endPage"], 8);
    }

    #[test]
    fn search_packs_whole_matches_into_the_remaining_fallback_budget() {
        let budget = ToolBudget::new(1650);
        let previous = budget
            .fit(|_| Ok(json!({"title":"X".repeat(280)})))
            .unwrap();
        let rows = (0..10).map(|id| {
            json!({
                "sectionId":id.to_string(), "bookId":"b", "title":"Chapter",
                "startPage": 5, "endPage":6, "snippet": "é".repeat(if id==0 {1000} else {240}),
            })
        });
        let result = budget.rows(json!({}), "matches", None, rows).unwrap();
        let found = result["matches"].as_array().unwrap();
        assert_eq!(found.len(), 2);
        assert_eq!(found[0]["sectionId"], "1");
        assert_eq!(found[1]["snippet"], "é".repeat(240));
        assert_eq!(result["truncated"], true);
        assert!(previous.to_string().len() + result.to_string().len() + 64 <= 1650);
    }

    #[test]
    fn outline_continues_after_actual_number_of_rows_delivered() {
        let rows = (5..13).map(|id| json!({"id":id, "title":"x".repeat(100)}));
        let result = ToolBudget::new(360)
            .rows(json!({}), "sections", Some(5), rows)
            .unwrap();
        assert_eq!(result["sections"][1]["id"], 6);
        assert_eq!(result["nextOffset"], 7);
        assert_eq!(result["truncated"], true);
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
