//! Rig tools scoped to the folder granted to this chat. Only user review can apply a proposal.

use rig::agent::AgentBuilder;
use rig::tool::{Tool, ToolContext};
use serde::Deserialize;
use serde_json::{json, Value};

use super::library::{fit_text, ToolBudget};
use super::projects::{Grant, ProjectChange, ReviewOutcome};
use crate::{
    error::{AppError, AppResult},
    runs::StreamEvent,
};
use tauri::ipc::Channel;

pub(crate) fn add_tools(
    builder: AgentBuilder,
    project: Grant,
    budget: ToolBudget,
    channel: Channel<StreamEvent>,
) -> AgentBuilder {
    let tools = ProjectTools {
        project,
        budget,
        channel,
    };
    let builder = builder
        .tool(List(tools.clone()))
        .tool(Read(tools.clone()))
        .tool(Search(tools.clone()));
    if tools.project.writable() {
        builder.tool(Write(tools.clone())).tool(Edit(tools))
    } else {
        builder
    }
}

#[derive(Clone)]
struct ProjectTools {
    project: Grant,
    budget: ToolBudget,
    channel: Channel<StreamEvent>,
}

impl ProjectTools {
    async fn run<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Grant, &ToolBudget) -> AppResult<T> + Send + 'static,
    ) -> AppResult<T> {
        let project = self.project.clone();
        let budget = self.budget.clone();
        tokio::task::spawn_blocking(move || work(&project, &budget))
            .await
            .map_err(|_| AppError::Invalid("Project operation stopped.".into()))?
    }

    async fn propose(
        &self,
        path: String,
        prepare: impl FnOnce(&Grant, &str) -> AppResult<ProjectChange> + Send + 'static,
    ) -> AppResult<Value> {
        let change = self.run(move |project, _| prepare(project, &path)).await?;
        // Reserve the longest receipt before asking the user for a decision.
        let mut result = self
            .budget
            .fit(|_| Ok(json!({"path": change.path, "status": "declined", "applied": false})))?;
        let outcome = self
            .project
            .review(change, |change| {
                self.channel
                    .send(StreamEvent::ProjectReview { change })
                    .map_err(|_| AppError::ChannelClosed)
            })
            .await?;
        result["status"] = json!(outcome.status());
        result["applied"] = json!(outcome == ReviewOutcome::Applied);
        Ok(result)
    }
}

#[derive(Deserialize)]
struct ListArgs {
    dir: Option<String>,
    offset: Option<usize>,
}

struct List(ProjectTools);

impl Tool for List {
    const NAME: &'static str = "project_list";
    type Args = ListArgs;
    type Output = Value;
    type Error = AppError;

    fn description(&self) -> String {
        "List one project directory. Entries are project-relative; directories end in /. Pass nextOffset as offset to continue.".into()
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "dir": {"type": "string", "description": "Project-relative directory; omit for the root"},
                "offset": {"type": "integer", "minimum": 0}
            },
            "additionalProperties": false
        })
    }

    async fn call(&self, _: &mut ToolContext, args: Self::Args) -> AppResult<Value> {
        self.0
            .run(move |project, budget| {
                let dir = args.dir.as_deref().unwrap_or_default();
                let dir = dir
                    .strip_suffix('/')
                    .filter(|s| !s.is_empty())
                    .unwrap_or(dir);
                let entries = project.list(dir)?;
                let offset = args.offset.unwrap_or(0);
                budget.rows(
                    json!({"dir": dir}),
                    "entries",
                    Some(offset),
                    entries.into_iter().skip(offset).map(Value::String),
                )
            })
            .await
    }
}

#[derive(Deserialize)]
struct ReadArgs {
    path: String,
    offset: Option<usize>,
    limit: Option<usize>,
}

struct Read(ProjectTools);

impl Tool for Read {
    const NAME: &'static str = "project_read";
    type Args = ReadArgs;
    type Output = Value;
    type Error = AppError;

    fn description(&self) -> String {
        "Read a page of a UTF-8 project file. Pass nextOffset as offset to continue. Use limit to leave room for other tools.".into()
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "path": {"type": "string", "description": "Project-relative file path"},
                "offset": {"type": "integer", "minimum": 0, "description": "Zero-based character offset"},
                "limit": {"type": "integer", "minimum": 1, "description": "Maximum characters to return"}
            },
            "required": ["path"],
            "additionalProperties": false
        })
    }

    async fn call(&self, _: &mut ToolContext, args: Self::Args) -> AppResult<Value> {
        self.0
            .run(move |project, budget| {
                let text = project.read(&args.path)?;
                let offset = args.offset.unwrap_or(0);
                budget.fit(|bytes| read_page(&args.path, &text, offset, args.limit, bytes))
            })
            .await
    }
}

fn read_page(
    path: &str,
    text: &str,
    offset: usize,
    limit: Option<usize>,
    bytes: usize,
) -> AppResult<Value> {
    let start = text
        .char_indices()
        .map(|(at, _)| at)
        .chain([text.len()])
        .nth(offset)
        .ok_or_else(|| AppError::Invalid("Offset is past the end of the file.".into()))?;
    let tail = &text[start..];
    let page = match limit {
        Some(0) => return Err(AppError::Invalid("Read limit must be positive.".into())),
        Some(n) if n < tail.len() => {
            &tail[..tail.char_indices().nth(n).map_or(tail.len(), |(at, _)| at)]
        }
        _ => tail,
    };
    // A character offset can't exceed the byte length. Reserve at least four digits for null.
    let mut result = json!({
        "path": path, "offset": offset, "nextOffset": text.len().max(1000),
        "truncated": false, "text": ""
    });
    let (slice, count) = fit_text(page, bytes.saturating_sub(result.to_string().len()))?;
    let more = slice.len() < tail.len();
    result["text"] = json!(slice);
    result["nextOffset"] = json!(more.then_some(offset + count));
    result["truncated"] = json!(offset > 0 || more);
    Ok(result)
}

#[derive(Deserialize)]
struct SearchArgs {
    path: String,
    query: String,
    offset: Option<usize>,
}

struct Search(ProjectTools);

impl Tool for Search {
    const NAME: &'static str = "project_search";
    type Args = SearchArgs;
    type Output = Value;
    type Error = AppError;

    fn description(&self) -> String {
        "Find case-sensitive literal text in one project file. Matches include a one-based line number, a character offset for project_read and a contextual snippet. Pass nextOffset as offset to continue searching.".into()
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "path": {"type": "string", "description": "Project-relative file path"},
                "query": {"type": "string", "minLength": 1, "description": "Exact text, not a regular expression"},
                "offset": {"type": "integer", "minimum": 0, "description": "Number of matches to skip"}
            },
            "required": ["path", "query"],
            "additionalProperties": false
        })
    }

    async fn call(&self, _: &mut ToolContext, args: Self::Args) -> AppResult<Value> {
        if args.query.is_empty() {
            return Err(AppError::Invalid("Search query cannot be empty.".into()));
        }
        self.0
            .run(move |project, budget| {
                let text = project.read(&args.path)?;
                let offset = args.offset.unwrap_or(0);
                budget.rows(
                    json!({"path": args.path}),
                    "matches",
                    Some(offset),
                    matches(&text, &args.query, offset),
                )
            })
            .await
    }
}

fn matches<'a>(text: &'a str, query: &'a str, skip: usize) -> impl Iterator<Item = Value> + 'a {
    let mut line = 1usize;
    let mut offset = 0usize;
    let mut previous = 0;
    text.match_indices(query).skip(skip).map(move |(at, _)| {
        let between = &text[previous..at];
        line += between.bytes().filter(|&b| b == b'\n').count();
        offset += between.chars().count();
        previous = at;

        // Bound even a single very long line or match, without splitting UTF-8.
        let start = text[..at]
            .char_indices()
            .rev()
            .nth(79)
            .map_or(0, |(i, _)| i);
        let end = text[at..]
            .char_indices()
            .nth(160)
            .map_or(text.len(), |(i, _)| at + i);
        json!({"line": line, "offset": offset, "snippet": &text[start..end]})
    })
}

#[derive(Deserialize)]
struct WriteArgs {
    path: String,
    content: String,
}

struct Write(ProjectTools);

impl Tool for Write {
    const NAME: &'static str = "project_write";
    type Args = WriteArgs;
    type Output = Value;
    type Error = AppError;

    fn description(&self) -> String {
        "Propose a new UTF-8 file or a complete replacement. Read existing files first. Nothing is applied without explicit user approval.".into()
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "path": {"type": "string", "description": "Project-relative file path in an existing directory"},
                "content": {"type": "string", "description": "Entire proposed file contents"}
            },
            "required": ["path", "content"],
            "additionalProperties": false
        })
    }

    async fn call(&self, _: &mut ToolContext, args: Self::Args) -> AppResult<Value> {
        self.0
            .propose(args.path, move |project, path| {
                project.propose(path, args.content)
            })
            .await
    }
}

#[derive(Deserialize)]
struct EditArgs {
    path: String,
    old: String,
    new: String,
}

struct Edit(ProjectTools);

impl Tool for Edit {
    const NAME: &'static str = "project_edit";
    type Args = EditArgs;
    type Output = Value;
    type Error = AppError;

    fn description(&self) -> String {
        "Propose replacing one unique exact text span in a previously read project file. Nothing is applied without explicit user approval.".into()
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "path": {"type": "string", "description": "Project-relative file path"},
                "old": {"type": "string", "minLength": 1, "description": "Text occurring exactly once, including whitespace"},
                "new": {"type": "string", "description": "Proposed replacement text"}
            },
            "required": ["path", "old", "new"],
            "additionalProperties": false
        })
    }

    async fn call(&self, _: &mut ToolContext, args: Self::Args) -> AppResult<Value> {
        self.0
            .propose(args.path, move |project, path| {
                project.edit(path, &args.old, &args.new)
            })
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_preserve_unicode_and_escaped_text_within_the_json_budget() {
        let text = "é\"\r\n界\\\u{1f}".repeat(40);
        let mut offset = 0;
        let mut combined = String::new();
        loop {
            let page = read_page("a\"b.txt", &text, offset, None, 130).unwrap();
            assert!(page.to_string().len() <= 130);
            combined.push_str(page["text"].as_str().unwrap());
            let Some(next) = page["nextOffset"].as_u64() else {
                break;
            };
            assert!(next as usize > offset);
            offset = next as usize;
            assert_eq!(offset, combined.chars().count());
        }
        assert_eq!(combined, text);
        assert!(read_page("a", &text, 0, None, 1).is_err());
    }

    #[test]
    fn character_limit_and_eof_do_not_skip_or_repeat_text() {
        let page = read_page("a", "a界éb", 1, Some(2), 512).unwrap();
        assert_eq!(page["text"], "界é");
        assert_eq!(page["nextOffset"], 3);
        assert_eq!(page["truncated"], true);
        let end = read_page("a", "a界éb", 4, None, 512).unwrap();
        assert_eq!(end["text"], "");
        assert!(end["nextOffset"].is_null());
        assert!(read_page("a", "a界éb", 5, None, 512).is_err());
        assert!(read_page("a", "abc", 0, Some(0), 512).is_err());
    }

    #[test]
    fn literal_search_pages_keep_absolute_line_and_character_positions() {
        let text = "éAX\r\nA. A.\na.\n界A.";
        let hits: Vec<_> = matches(text, "A.", 1).collect();
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0]["line"], 2);
        assert_eq!(hits[0]["offset"], 8);
        assert_eq!(hits[1]["line"], 4);
        let offset = hits[1]["offset"].as_u64().unwrap() as usize;
        assert_eq!(
            read_page("a", text, offset, None, 512).unwrap()["text"],
            "A."
        );
    }

    #[test]
    fn snippets_bound_long_lines_around_multiline_matches() {
        let text = format!("{}needle\n  next{}", "界".repeat(500), "é".repeat(500));
        let hit = matches(&text, "needle\n  next", 0).next().unwrap();
        let snippet = hit["snippet"].as_str().unwrap();
        assert!(snippet.contains("界needle\n  nexté"));
        assert!(snippet.chars().count() <= 240);
    }
}
