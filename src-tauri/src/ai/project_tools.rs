//! Rig tools scoped to the folder and write policy granted to this chat.

use rig::agent::AgentBuilder;
use rig::tool::{Tool, ToolContext, ToolExecutionError};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
};

use super::library::{fit_text, ToolBudget};
use super::projects::{Grant, ProjectChange, ReviewOutcome};
use crate::{
    db::models::MessagePart,
    error::{AppError, AppResult},
    runs::StreamEvent,
};
use tauri::ipc::Channel;
mod discovery;

// Only publish validation messages authored by the project tools. Rig's
// default hides those too; arbitrary database, OS and provider errors stay private.
pub(super) const ERROR_PREFIX: &str = "Project: ";
fn project_error(error: AppError) -> ToolExecutionError {
    let feedback = match &error {
        AppError::Invalid(message) => message.as_str(),
        AppError::NotFound(_) => "File or folder not found. Use project_list to check the relative path and parent directory.",
        AppError::Io(_) => "File access failed. Check the folder and file permissions before retrying.",
        AppError::ChannelClosed => "The review window closed. No approval was received.",
        _ => "Project access is unavailable. Ask the user to reconnect the folder.",
    };
    let text = format!("{ERROR_PREFIX}{feedback}");
    ToolExecutionError::from_error(error).with_model_feedback(text)
}

// Only the compact decision goes to Rig. The desktop keeps each approved
// revision until Rig projects its result, or the stream ends mid-batch.
#[derive(Clone, Default)]
pub(super) struct AppliedEdits(Arc<Mutex<VecDeque<Applied>>>);

struct Applied {
    id: String,
    name: &'static str,
    path: String,
    result: Value,
    content: Option<String>,
}

impl Applied {
    fn part(&self) -> MessagePart {
        let mut input = json!({"path":self.path});
        if let Some(content) = &self.content {
            input["content"] = json!(content);
        }
        MessagePart::Tool {
            id: self.id.clone(),
            name: self.name.into(),
            arguments: input.to_string(),
            result: Some(self.result.to_string()),
            is_error: false,
        }
    }
}

impl AppliedEdits {
    pub(super) fn record(&self, change: ProjectChange, edit: Option<Value>) -> MessagePart {
        let name = if edit.is_some() {
            Edit::NAME
        } else {
            Write::NAME
        };
        let mut result = json!({"path":change.path,"status":"applied","applied":true,"created":change.before.is_none()});
        let content = if let Some(before) = change.before {
            result["context"] =
                edit.unwrap_or_else(|| super::projects::write_context(&before, &change.after));
            None
        } else {
            Some(change.after)
        };
        // Neither the review capability nor a model-supplied call ID is a
        // durable identity for this action.
        let applied = Applied {
            id: crate::db::repo::new_id(),
            name,
            path: change.path,
            result,
            content,
        };
        let part = applied.part();
        self.0.lock().unwrap().push_back(applied);
        part
    }

    pub(super) fn decorate(&self, receipt: &mut Value) -> Option<String> {
        if receipt["applied"] != true {
            return None;
        }
        let path = receipt["path"].as_str()?;
        let mut queue = self.0.lock().unwrap();
        let i = queue.iter().position(|entry| entry.path == path)?;
        let entry = queue.remove(i)?;
        *receipt = entry.result;
        Some(entry.id)
    }

    pub(super) fn finish(&self, record: &mut super::message_parts::RunRecord) {
        for entry in self.0.lock().unwrap().drain(..) {
            record.recover_applied(&entry.path, entry.part());
        }
    }
}

pub(crate) fn add_tools(
    builder: AgentBuilder,
    project: Grant,
    budget: ToolBudget,
    channel: Channel<StreamEvent>,
    db: &toasty::Db,
) -> AgentBuilder {
    let destination = if project.auto_apply() {
        Destination::Automatic(db.clone())
    } else {
        Destination::Review(channel)
    };
    let tools = ProjectTools {
        project,
        budget,
        destination,
    };
    let builder = builder
        .tool(List(tools.clone()))
        .tool(discovery::Glob(tools.clone()))
        .tool(discovery::Grep(tools.clone()))
        .tool(Read(tools.clone()))
        .tool(Search(tools.clone()));
    if tools.project.writable() {
        builder.tool(Write(tools.clone())).tool(Edit(tools))
    } else {
        builder
    }
}

#[derive(Clone)]
enum Destination {
    Review(Channel<StreamEvent>),
    Automatic(toasty::Db),
}
#[derive(Clone)]
struct ProjectTools {
    project: Grant,
    budget: ToolBudget,
    destination: Destination,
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

    async fn review(&self, change: ProjectChange, edit: Option<Value>) -> AppResult<Value> {
        let created = change.before.is_none();
        // Reserve receipt space before any write.
        let mut result = self.budget.receipt(
            json!({"path": change.path, "status": "declined", "applied": false,"created":false}),
        )?;
        let outcome = match &self.destination {
            Destination::Automatic(db) => {
                self.project
                    .apply_automatically(db.clone(), change, edit)
                    .await?
            }
            Destination::Review(channel) => {
                self.project
                    .review(change, edit, |change| {
                        channel
                            .send(StreamEvent::ProjectReview { change })
                            .map_err(|_| AppError::ChannelClosed)
                    })
                    .await?
            }
        };
        result["status"] = json!(outcome.status());
        result["applied"] = json!(outcome == ReviewOutcome::Applied);
        result["created"] = json!(created && outcome == ReviewOutcome::Applied);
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

    fn map_error(&self, error: AppError) -> ToolExecutionError {
        project_error(error)
    }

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
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ReadArgs {
    path: String,
    offset: Option<usize>,
    limit: Option<usize>,
    start_line: Option<usize>,
    end_line: Option<usize>,
}
impl ReadArgs {
    fn window<'a>(&self, text: &'a str) -> AppResult<(&'a str, usize)> {
        if self.start_line.is_none() && self.end_line.is_none() {
            return Ok((text, self.offset.unwrap_or(0)));
        }
        if self.offset.is_some() || self.limit.is_some() {
            return Err(AppError::Invalid(
                "Use either startLine/endLine or offset/limit, not both.".into(),
            ));
        }
        let start = self.start_line.unwrap_or(1);
        if start == 0 || self.end_line.is_some_and(|end| end < start) {
            return Err(AppError::Invalid(
                "Use one-based lines with endLine at or after startLine.".into(),
            ));
        }
        let mut lines = text.split_inclusive('\n');
        let mut from = 0;
        for _ in 1..start {
            from += lines
                .next()
                .ok_or_else(|| AppError::Invalid("startLine is past the end of the file.".into()))?
                .len();
        }
        let Some(first) = lines.next() else {
            if start == 1 {
                return Ok((text, 0));
            }
            return Err(AppError::Invalid(
                "startLine is past the end of the file.".into(),
            ));
        };
        let end = if let Some(end) = self.end_line {
            from + first.len() + lines.take(end - start).map(str::len).sum::<usize>()
        } else {
            text.len()
        };
        Ok((&text[..end], text[..from].chars().count()))
    }
}

struct Read(ProjectTools);

impl Tool for Read {
    const NAME: &'static str = "project_read";
    type Args = ReadArgs;
    type Output = Value;
    type Error = AppError;

    fn map_error(&self, error: AppError) -> ToolExecutionError {
        project_error(error)
    }

    fn description(&self) -> String {
        "Read a UTF-8 project file. Request inclusive one-based startLine/endLine OR zero-based character offset/limit. For a budget-cut page continue with nextOffset as offset, without line arguments. If moreInNewTurn is true wait for the next turn.".into()
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "path": {"type": "string", "description": "Project-relative file path"},
                "startLine":{"type":"integer","minimum":1,"description":"First line, inclusive (default 1)"},
                "endLine":{"type":"integer","minimum":1,"description":"Last line, inclusive (default EOF)"},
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
                let (window, offset) = args.window(&text)?;
                budget.fit(|bytes| {
                    let mut page = project_page(&args.path, window, offset, args.limit, bytes)?;
                    if window.len() < text.len() {
                        page["truncated"] = json!(true);
                    }
                    Ok(page)
                })
            })
            .await
    }
}

// Leave room for another read or a targeted search. If the entire remainder
// fits, prefer one complete read over an unnecessary continuation.
fn project_page(
    path: &str,
    text: &str,
    offset: usize,
    limit: Option<usize>,
    bytes: usize,
) -> AppResult<Value> {
    let mut page = read_page(path, text, offset, limit, bytes)?;
    if page["nextOffset"].is_null() {
        return Ok(page);
    }
    let free = bytes.saturating_sub(page.to_string().len());
    // A next request needs room for another envelope as well as useful text.
    let headroom = serde_json::to_string(path).unwrap().len() + 256;
    if free >= headroom {
        return Ok(page);
    }
    if bytes >= headroom * 2 {
        return read_page(path, text, offset, limit, bytes - (bytes / 3).max(headroom));
    }
    page = read_page(path, text, offset, limit, bytes.saturating_sub(32))?;
    page["moreInNewTurn"] = json!(true);
    Ok(page)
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
        "startLine": 1 + text[..start].bytes().filter(|&b| b == b'\n').count(),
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

    fn map_error(&self, error: AppError) -> ToolExecutionError {
        project_error(error)
    }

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

    fn map_error(&self, error: AppError) -> ToolExecutionError {
        project_error(error)
    }

    fn description(&self) -> String {
        "Write a new UTF-8 file or a complete replacement. Read existing files first. The folder’s write policy controls review.".into()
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
        let change = self
            .0
            .run(move |project, _| project.propose(&args.path, args.content))
            .await?;
        self.0.review(change, None).await
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EditArgs {
    path: String,
    edits: Vec<super::projects::Replacement>,
}

struct Edit(ProjectTools);

impl Tool for Edit {
    const NAME: &'static str = "project_edit";
    type Args = EditArgs;
    type Output = Value;
    type Error = AppError;

    fn map_error(&self, error: AppError) -> ToolExecutionError {
        project_error(error)
    }

    fn description(&self) -> String {
        "After project_read or project_search returns for this path, make one or more non-overlapping exact replacements against the same original text. The file batch is applied together. Read again after applying. Use separate calls for different files.".into()
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "path": {"type": "string", "description": "Project-relative file path"},
                "edits": {"type":"array", "minItems":1, "items":{
                    "type":"object", "additionalProperties":false, "required":["old","new"],
                    "properties":{
                        "old":{"type":"string","minLength":1,"description":"Text occurring exactly once in the original, including whitespace"},
                        "new":{"type":"string","description":"Replacement, or empty to remove this passage"}
                    }
                }}
            },
            "required": ["path", "edits"],
            "additionalProperties": false
        })
    }

    async fn call(&self, _: &mut ToolContext, args: Self::Args) -> AppResult<Value> {
        let (change, context) = self
            .0
            .run(move |project, _| project.edit(&args.path, &args.edits))
            .await?;
        self.0.review(change, Some(context)).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use rig::serve::adapters::ToolAdapter;

    pub(super) fn writable_tools(dir: &tempfile::TempDir, bytes: usize) -> ProjectTools {
        use crate::ai::projects::Projects;
        use crate::runs::CancelFlag;
        use tauri::ipc::InvokeResponseBody;
        let projects = Projects::default();
        let id = projects.attach(dir.path().to_owned(), "chat").unwrap().id;
        projects
            .access(
                &id,
                crate::ai::projects::ProjectAccess {
                    writable: true,
                    auto_apply: false,
                },
            )
            .unwrap();
        let project = projects.grant(&id, "chat", CancelFlag::default()).unwrap();
        let channel = Channel::new(move |message| {
            let InvokeResponseBody::Json(body) = message else {
                panic!("expected a review")
            };
            let event: Value = serde_json::from_str(&body).unwrap();
            assert_eq!(event["event"], "projectReview");
            projects
                .resolve(&id, event["change"]["revision"].as_str().unwrap(), true)
                .unwrap();
            Ok(())
        });
        ProjectTools {
            project,
            budget: ToolBudget::new(bytes).reserve_review(),
            destination: Destination::Review(channel),
        }
    }

    #[tokio::test]
    async fn auto_apply_is_scoped_persistent_and_requires_an_unchanged_file() {
        use crate::ai::projects::{ProjectAccess, Projects};
        use crate::db::{
            models::{MessagePart, MessageRole},
            repo,
        };
        use crate::runs::CancelFlag;
        let db = crate::db::open_url("sqlite::memory:").await.unwrap();
        let chat = repo::create_conversation(&db).await.unwrap().id;
        repo::add_message(
            &db,
            "u".into(),
            &chat,
            MessageRole::User,
            vec![MessagePart::Text {
                text: "edit".into(),
            }],
        )
        .await
        .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let projects = Projects::default();
        let info = projects.attach(dir.path().into(), &chat).unwrap();
        assert!(!info.access.writable && info.access.auto_apply);
        let mode = ProjectAccess {
            writable: true,
            ..info.access
        };
        projects.access(&info.id, mode).unwrap();
        let grant = projects
            .grant(&info.id, &chat, CancelFlag::default())
            .unwrap();
        let tools = ProjectTools {
            project: grant.clone(),
            budget: ToolBudget::new(10000),
            destination: Destination::Automatic(db.clone()),
        };
        let write = ToolAdapter::new(Write(tools.clone()));
        let edit = ToolAdapter::new(Edit(tools));
        let path = dir.path().join("note.txt");
        let created = write
            .run(json!({"path":"note.txt","content":"before"}))
            .await
            .unwrap();
        assert_eq!(created.as_json().unwrap()["created"], true);
        assert_eq!(grant.read("note.txt").unwrap(), "before");
        let args = json!({"path":"note.txt","edits":[{"old":"before","new":"after"}]});
        let edited = edit.run(args.clone()).await.unwrap();
        assert_eq!(edited.as_json().unwrap()["applied"], true);
        assert_eq!(grant.read("note.txt").unwrap(), "after");
        std::fs::write(&path, "external").unwrap();
        assert!(write
            .run(json!({"path":"note.txt","content":"clobbered"}))
            .await
            .is_err());
        assert_eq!(std::fs::read_to_string(path).unwrap(), "external");
        let messages = repo::list_messages(&db, &chat).await.unwrap();
        assert_eq!(messages[1].parts.len(), 2);
        let pending = grant.propose("later", "new".into()).unwrap();
        projects
            .access(
                &info.id,
                ProjectAccess {
                    auto_apply: false,
                    ..mode
                },
            )
            .unwrap();
        assert!(grant.apply_automatically(db, pending, None).await.is_err());
        assert!(!dir.path().join("later").exists());
    }
    #[tokio::test]
    async fn interrupted_batch_keeps_applied_sibling_without_pending_code() {
        use crate::ai::message_parts::RunRecord;
        let dir = tempfile::tempdir().unwrap();
        let tools = writable_tools(&dir, 4096);
        let mut record = RunRecord::default();
        let first = json!({"path":"waiting.txt","content":"not approved"});
        let second = json!({"path":"made.txt","content":"approved text"});
        for (id, input) in [("a", &first), ("b", &second)] {
            record.push(&StreamEvent::ToolCall {
                id: id.into(),
                name: "project_write".into(),
                arguments: input.to_string(),
            });
        }
        let edits = tools.project.applied.clone();
        let _ = ToolAdapter::new(Write(tools)).run(second).await.unwrap();
        edits.finish(&mut record);
        assert_eq!(record.parts.len(), 2);
        assert!(matches!(
            &record.parts[0],
            MessagePart::Tool { result: None, .. }
        ));
        assert!(!serde_json::to_string(&record.parts)
            .unwrap()
            .contains("not approved"));
        let MessagePart::Tool {
            arguments,
            result: Some(result),
            ..
        } = &record.parts[1]
        else {
            panic!()
        };
        assert_eq!(
            serde_json::from_str::<Value>(result).unwrap()["created"],
            true
        );
        assert_eq!(
            serde_json::from_str::<Value>(arguments).unwrap()["content"],
            "approved text"
        );
    }

    #[tokio::test]
    async fn fallback_model_can_explore_edit_and_verify_a_small_file_in_one_run() {
        use crate::ai::{library::project_output_bytes, provider};
        use crate::db::models::ProviderKind;
        let source = format!(
            "<head>\n  <title>Counter</title>\n</head>\n{}",
            "  <button>Test</button>\n".repeat(82)
        );
        let dir = tempfile::tempdir().unwrap();
        let path = "counter.html";
        let file = dir.path().join(path);
        std::fs::write(&file, &source).unwrap();
        let window = provider::input_budget(ProviderKind::OpenaiCompatible, "custom");
        let tools = writable_tools(&dir, project_output_bytes(window - 512));
        let list = ToolAdapter::new(List(tools.clone()))
            .run(json!({}))
            .await
            .unwrap();
        assert_eq!(list.as_json().unwrap()["entries"][0], path);
        let read = ToolAdapter::new(Read(tools.clone()));
        let result = read.run(json!({"path":path})).await.unwrap();
        let page = result.as_json().unwrap();
        assert_eq!(page["text"], source);
        assert_eq!(page["truncated"], false);
        assert!(page["nextOffset"].is_null());
        let found = ToolAdapter::new(Search(tools.clone()))
            .run(json!({"path":path,"query":"<title>"}))
            .await
            .unwrap();
        assert_eq!(
            found.as_json().unwrap()["matches"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        let old = "  <title>Counter</title>";
        let new = "  <title>Test Application</title>";
        let receipt = ToolAdapter::new(Edit(tools))
            .run(json!({"path":path,"edits":[{"old":old,"new":new}]}))
            .await
            .unwrap();
        assert_eq!(receipt.as_json().unwrap()["applied"], true);
        let verified = read.run(json!({"path":path})).await.unwrap();
        assert_eq!(
            verified.as_json().unwrap()["text"],
            source.replace(old, new)
        );
    }

    #[tokio::test]
    async fn batch_uses_original_matches_and_never_applies_a_partial_edit() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("names.txt");
        let source = "éclair\r\napple pear\r\nend";
        std::fs::write(&file, source).unwrap();
        let tools = writable_tools(&dir, 4096);
        let edits = tools.project.applied.clone();
        let edit = ToolAdapter::new(Edit(tools.clone()));
        ToolAdapter::new(Read(tools))
            .run(json!({"path":"names.txt"}))
            .await
            .unwrap();
        for (batch, reason) in [
            (json!([]), "at least one"),
            (
                json!([{"old":"éclair","new":"cake"},{"old":"cake","new":"cookie"}]),
                "Edit 2",
            ),
            (
                json!([{"old":"apple pear","new":"fruit"},{"old":"pear","new":"peach"}]),
                "overlap",
            ),
        ] {
            let error = edit
                .run(json!({"path":"names.txt","edits":batch}))
                .await
                .unwrap_err();
            assert!(error.model_feedback().unwrap().contains(reason));
            assert_eq!(std::fs::read_to_string(&file).unwrap(), source);
        }
        let applied = edit
            .run(json!({"path":"names.txt","edits":[
                {"old":"end","new":""},
                {"old":"apple","new":"éclair"},
                {"old":"éclair","new":"apple"}
            ]}))
            .await
            .unwrap();
        let mut result = applied.as_json().unwrap().clone();
        let expected = "apple\r\néclair pear\r\n";
        assert_eq!(std::fs::read_to_string(file).unwrap(), expected);
        assert!(result.get("context").is_none());
        edits.decorate(&mut result);
        assert_eq!(result["context"]["before"], source);
        assert_eq!(result["context"]["after"], expected);
    }

    #[test]
    fn long_file_can_continue_until_the_page_signals_a_new_turn() {
        let text = "a界\n".repeat(8000);
        let budget = ToolBudget::new(4500).reserve_review();
        let mut offset = 0;
        for n in 0..10 {
            let result = budget
                .fit(|room| project_page("a.txt", &text, offset, None, room))
                .unwrap();
            let next = result["nextOffset"].as_u64().unwrap() as usize;
            assert!(next > offset);
            assert_eq!(
                result["text"],
                text.chars()
                    .skip(offset)
                    .take(next - offset)
                    .collect::<String>()
            );
            if result["moreInNewTurn"] == true {
                assert!(n >= 1);
                assert!(budget
                    .receipt(json!({"path":"a.txt","applied":true}))
                    .is_ok());
                return;
            }
            offset = next;
        }
        panic!("missing context boundary");
    }

    #[tokio::test]
    async fn counter_edit_explains_failures_and_can_recover_after_a_large_read() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("counter.html");
        let old = "  <title>Counter</title>";
        let new = "  <title>Test Application</title>";
        let page = format!("<head>\n{old}\n</head>\n{}", "x".repeat(4000));
        std::fs::write(&file, &page).unwrap();
        let tools = writable_tools(&dir, 1650);
        let edits = tools.project.applied.clone();
        let edit = ToolAdapter::new(Edit(tools.clone()));
        let read = ToolAdapter::new(Read(tools));
        let args = json!({"path":"counter.html","edits":[{"old":old,"new":new}]});
        let error = edit.run(args.clone()).await.unwrap_err();
        assert!(error.model_feedback().unwrap().contains("project_read"));
        let result = read.run(json!({"path":"counter.html"})).await.unwrap();
        assert_eq!(result.as_json().unwrap()["truncated"], true);
        for (passage, reason) in [
            ("   <title>Counter</title>", "not found"),
            ("xxx", "more than once"),
            ("", "empty"),
        ] {
            let error = edit
                .run(json!({"path":"counter.html","edits":[{"old":passage,"new":new}]}))
                .await
                .unwrap_err();
            assert!(error.model_feedback().unwrap().contains(reason));
        }
        assert_eq!(std::fs::read_to_string(&file).unwrap(), page);
        let result = edit.run(args.clone()).await.unwrap();
        assert_eq!(result.as_json().unwrap()["applied"], true);
        let mut display = result.as_json().unwrap().clone();
        assert!(display.get("context").is_none());
        edits.decorate(&mut display);
        assert_eq!(display["context"]["before"], page);
        assert_eq!(display["context"]["after"], page.replace(old, new));
        assert_eq!(
            std::fs::read_to_string(file).unwrap(),
            page.replace(old, new)
        );
        let error = edit.run(args).await.unwrap_err();
        assert!(error.model_feedback().unwrap().contains("project_read"));
    }

    #[test]
    fn internal_diagnostics_stay_out_of_model_feedback() {
        for error in [
            AppError::Io("private path".into()),
            AppError::Database("private query".into()),
        ] {
            let mapped = project_error(error);
            assert!(mapped.message().contains("private"));
            assert!(!mapped.model_feedback().unwrap().contains("private"));
        }
    }

    #[test]
    fn pages_preserve_unicode_and_escaped_text_within_the_json_budget() {
        let text = "é\"\r\n界\\\u{1f}".repeat(40);
        let mut offset = 0;
        let mut combined = String::new();
        loop {
            let page = read_page("a\"b.txt", &text, offset, None, 130).unwrap();
            assert!(page.to_string().len() <= 130);
            assert_eq!(page["startLine"], 1 + combined.matches('\n').count());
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

    #[tokio::test]
    async fn inclusive_line_ranges_use_file_coordinates_and_keep_original_endings() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("sample"), "界\r\n\r\nthird\nlast").unwrap();
        let read = ToolAdapter::new(Read(writable_tools(&dir, 8192)));
        for (args, expected, start, offset) in [
            (
                json!({"path":"sample","startLine":2,"endLine":3}),
                "\r\nthird\n",
                2,
                3,
            ),
            (json!({"path":"sample","endLine":1}), "界\r\n", 1, 0),
            (
                json!({"path":"sample","startLine":4,"endLine":30}),
                "last",
                4,
                11,
            ),
            (json!({"path":"sample","startLine":3}), "third\nlast", 3, 5),
        ] {
            let reply = read.run(args).await.unwrap();
            let page = reply.as_json().unwrap();
            assert_eq!(page["text"], expected);
            assert_eq!(page["startLine"], start);
            assert_eq!(page["offset"], offset);
            assert!(page["nextOffset"].is_null());
        }
        for args in [
            json!({"path":"sample","startLine":5}),
            json!({"path":"sample","startLine":0}),
            json!({"path":"sample","endLine":2,"startLine":3}),
            json!({"path":"sample","startLine":1,"offset":0}),
        ] {
            assert!(read.run(args).await.is_err());
        }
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
