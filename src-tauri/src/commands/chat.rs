use rig::completion::Message as RigMessage;
use rig::message::{
    AssistantContent, AssistantMessage, ToolCall as RigToolCall, ToolFunction, ToolName,
    ToolResult as RigToolResult, ToolResultContent,
};
use serde::Deserialize;
use specta::Type;
use tauri::{ipc::Channel, State};
use toasty::Db;

use super::providers::{self, ModelRef};
use crate::ai::chat_stream::{self, ChatPrompt};
use crate::ai::library::{self, LibraryScope};
use crate::ai::message_parts::RunRecord;
use crate::db::models::{Message, MessagePart, MessageRole, NoteStatus};
use crate::db::repo;
use crate::error::{AppError, AppResult};
use crate::runs::{self, CancelFlag, CancelRegistry, Completion, StreamEvent};
use crate::secrets::Secrets;

const TITLE_MAX_CHARS: usize = 48;

#[derive(Debug, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SendMessage {
    pub request_id: String,
    pub conversation_id: String,
    pub text: String,
    /// Ids chosen by the frontend so its local state matches the database without a refetch.
    pub user_message_id: String,
    pub assistant_message_id: String,
    pub model: ModelRef,
    pub replace: bool,
    pub library: LibraryScope,
    pub project_id: Option<String>,
    pub thinking: Option<crate::ai::thinking::Thinking>,
    /// A note or chapter explicitly attached from its reader.
    pub source: Option<StudySource>,
}

#[derive(Debug, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum StudySource {
    Section { id: String },
    Note { id: String },
}

/// Persists the user message, streams the reply and persists it too.
/// Failures are also delivered as a final `error` event on the channel.
#[tauri::command]
#[specta::specta]
pub async fn send_message(
    request: SendMessage,
    channel: Channel<StreamEvent>,
    db: State<'_, Db>,
    secrets: State<'_, Secrets>,
    registry: State<'_, CancelRegistry>,
    projects: State<'_, crate::ai::projects::Projects>,
) -> AppResult<()> {
    let registration = match registry.register(&request.request_id, &request.conversation_id) {
        Ok(r) => r,
        Err(e) => {
            let _ = channel.send(
                crate::runs::FinalEvent::Error {
                    kind: e.kind().into(),
                    message: e.to_string(),
                }
                .into(),
            );
            return Err(e);
        }
    };
    runs::execute(registration, &channel, |cancel| {
        run(request, &channel, &db, &secrets, &projects, cancel)
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub fn cancel_message(request_id: String, registry: State<'_, CancelRegistry>) {
    registry.cancel(&request_id);
}

async fn run(
    request: SendMessage,
    channel: &Channel<StreamEvent>,
    db: &Db,
    secrets: &Secrets,
    projects: &crate::ai::projects::Projects,
    cancel: CancelFlag,
) -> AppResult<Completion> {
    let SendMessage {
        conversation_id,
        text,
        user_message_id,
        assistant_message_id,
        model,
        replace,
        library,
        project_id,
        thinking,
        source,
        ..
    } = request;
    let conversation_id = conversation_id.as_str();
    if text.trim().is_empty() {
        return Err(AppError::Invalid("message is empty".into()));
    }
    let model = providers::clean_model(model)?;
    let connection = providers::connection(db, secrets, &model.provider_id).await?;
    let conv = repo::get_conversation(db, conversation_id).await?;
    repo::set_conversation_model(db, conversation_id, &model.provider_id, &model.model).await?;

    let window = crate::ai::provider::input_budget(connection.kind, &model.model);
    let supports_tools = crate::ai::provider::supports_tools(connection.kind, &model.model);
    if project_id.is_some() && !supports_tools {
        return Err(AppError::Invalid(
            "Choose a model with tool support or disconnect the project.".into(),
        ));
    }
    let project = project_id
        .map(|id| projects.grant(&id, conversation_id, cancel.clone()))
        .transpose()?;
    let has_books = library != LibraryScope::Off && supports_tools && library.has_books(db).await?;
    let tool_reserve = if has_books || project.is_some() {
        window / 3
    } else {
        0
    };
    let prompt_budget = window - tool_reserve;
    let (prompt, attached) = if let Some(source) = source {
        let (prompt, citation) =
            attach_source(db, &library, source, &text, prompt_budget, has_books).await?;
        (prompt, Some(citation))
    } else {
        (text.clone(), None)
    };
    let mut messages = repo::list_messages(db, conversation_id).await?;
    // Project code is local evidence, never a source of current file contents.
    // Keep only compact change receipts with an attached project; re-read before editing.
    for m in &mut messages {
        filter_history(
            &mut m.parts.0,
            project.is_some(),
            has_books && library == LibraryScope::All,
        );
    }
    // An initial send rejected before persistence can still be retried.
    let replacing = replace && messages.iter().any(|m| m.id == user_message_id);
    if replacing {
        let index = messages
            .iter()
            .rposition(|m| m.role == MessageRole::User)
            .filter(|&i| messages[i].id == user_message_id)
            .ok_or_else(|| AppError::Invalid("Only the latest exchange can be replaced.".into()))?;
        messages.truncate(index);
    }
    let is_first = messages.is_empty();
    let mut budget = prompt_budget.checked_sub(prompt.len()).ok_or_else(|| {
        AppError::Invalid(
            "Message too long for this model. Shorten it or choose another model.".into(),
        )
    })?;
    // Preserve enough working room for reads and verification in long project chats.
    // A large explicit prompt can still use the original prompt allowance.
    let mut unused = budget;
    let history_floor = if project.is_some() {
        window / 2 - tool_reserve
    } else {
        0
    };
    let mut start = messages.len();
    for (i, message) in messages.iter().enumerate().rev() {
        let cost = serde_json::to_vec(&message.parts.0)
            .map_err(|e| AppError::Invalid(e.to_string()))?
            .len()
            + 32;
        if cost > budget.saturating_sub(history_floor) {
            break;
        }
        budget -= cost;
        if message.role == MessageRole::User {
            start = i;
            unused = budget;
        }
    }
    // Count only complete exchanges. The rest of the input window is available
    // for this run's file tools, even if the oldest exchange did not fit.
    let tool_budget = if project.is_some() {
        library::project_output_bytes(tool_reserve + unused)
    } else {
        tool_reserve
    };
    messages.drain(..start);
    let history: Vec<RigMessage> = messages.into_iter().flat_map(message_history).collect();

    if !replacing {
        repo::add_message(
            db,
            user_message_id.clone(),
            conversation_id,
            MessageRole::User,
            vec![MessagePart::Text { text: text.clone() }],
        )
        .await?;
        auto_title(db, conv, &text, is_first, channel).await?;
    }

    let mut record = RunRecord::default();
    let result = chat_stream::stream_response(
        ChatPrompt {
            db,
            connection: &connection,
            model: &model.model,
            history,
            prompt,
            scope: has_books.then_some(library),
            project,
            thinking,
            tool_budget,
            attached,
        },
        &cancel,
        channel,
        &mut record,
    )
    .await;

    // The chat may have been deleted mid-stream; never leave orphaned rows.
    if matches!(
        repo::get_conversation(db, conversation_id).await,
        Err(AppError::NotFound(_))
    ) {
        return result;
    }

    if replacing {
        if matches!(result, Ok(Completion::Done)) {
            if !record
                .parts
                .iter()
                .any(|p| matches!(p,MessagePart::Text{text} if !text.trim().is_empty()))
            {
                return Err(AppError::Provider(
                    "No replacement received. Previous reply kept.".into(),
                ));
            }
            repo::replace_exchange(
                db,
                conversation_id,
                &user_message_id,
                text,
                assistant_message_id,
                record.parts,
            )
            .await?;
        }
    } else if !record.parts.is_empty() {
        repo::add_message(
            db,
            assistant_message_id,
            conversation_id,
            MessageRole::Assistant,
            record.parts,
        )
        .await?;
    }
    repo::touch_conversation(db, conversation_id).await?;
    result
}

fn filter_history(parts: &mut Vec<MessagePart>, project: bool, books: bool) {
    parts.retain_mut(|part| {
        let MessagePart::Tool{name,result,..}=part else{return true};
        if !name.starts_with("project_"){return books;}
        if !project || !matches!(name.as_str(),"project_edit"|"project_write"){return false;}
        let Some(decision)=result.as_deref().and_then(|s|serde_json::from_str::<serde_json::Value>(s).ok()) else{return false};
        let action=match (decision["status"].as_str(),decision["applied"].as_bool()) {
            (Some("applied"),Some(true)) if decision["created"]==true=>"Created",
            (Some("applied"),Some(true))=>"Edited",
            (Some("declined"),Some(false))=>"Declined",
            (Some("conflict"),Some(false))=>"Not applied",
            _=>return false,
        };
        let Some(path)=decision["path"].as_str() else{return false};
        *part=MessagePart::Text{text:format!("\n[Past project action: {action} {path:?}. Verify the current folder and file before relying on it.]\n")};
        true
    });
}

/// Return only provenance to the UI, never a second copy of the source body.
async fn attach_source(
    db: &Db,
    scope: &LibraryScope,
    source: StudySource,
    question: &str,
    budget: usize,
    tools: bool,
) -> AppResult<(String, serde_json::Value)> {
    use serde_json::json;
    let note;
    let section;
    let (owner, title, content, passage, mut citation) = match source {
        StudySource::Note { id } => {
            note = repo::get_note(db, &id).await?;
            if !scope.allows(&note.book_id) {
                return Err(AppError::Invalid(
                    "Selected note is outside the chat scope.".into(),
                ));
            }
            if note.status == NoteStatus::Generating {
                return Err(AppError::Invalid(
                    "Wait for the note to finish before asking about it.".into(),
                ));
            }
            (
                &note.book_id,
                &note.title,
                &note.content,
                None,
                json!({"bookId":note.book_id,"noteId":note.id,"title":note.title}),
            )
        }
        StudySource::Section { id } => {
            section = library::section_source(db, scope, &id).await?;
            (
                &section.book_id,
                &section.title,
                &section.text,
                Some(&section),
                json!({"bookId":section.book_id,"sectionId":section.id,"title":section.title}),
            )
        }
    };
    if content.trim().is_empty() {
        return Err(AppError::Invalid(
            "The selected source has no text to send.".into(),
        ));
    }
    let book = repo::get_book(db, owner).await?;
    let kind = if passage.is_some() { "section" } else { "note" };
    let label = format!("Selected {kind}: {} · {title}", book.title);
    const OPEN: &str = "\n<source>\n";
    const CLOSE: &str = "\n</source>\n\n";
    let available = budget.saturating_sub(label.len() + OPEN.len() + CLOSE.len() + question.len());
    let mut end = content.floor_char_boundary(available.min(content.len()));
    let total = content.chars().count();
    let mut coverage = String::new();
    // Header length changes with page numbers, character counts and continuation.
    // Refit on UTF-8 boundaries before assembling the prompt once.
    loop {
        use std::fmt::Write;
        let excerpt = &content[..end];
        if excerpt.trim().is_empty() {
            return Err(AppError::Invalid(
                "No room for the selected source. Shorten your message or choose another model."
                    .into(),
            ));
        }
        let truncated = end < content.len();
        let included = if truncated {
            excerpt.chars().count()
        } else {
            total
        };
        coverage.clear();
        if truncated {
            write!(coverage, "\nExcerpt only: first {included} of {total} characters. Do not assume coverage of the entire {kind}.").unwrap();
        } else {
            write!(coverage, "\nFull {kind} text ({total} characters).").unwrap();
        }
        if let Some(s) = passage {
            let (first, last) = library::passage_pages(s, 0, end);
            citation["startPage"] = json!(first);
            citation["endPage"] = json!(last);
            write!(coverage, " PDF pages {first}–{last}.").unwrap();
            if truncated && tools {
                write!(
                    coverage,
                    " Continue with read_section(section_id=\"{}\", offset={included}) if needed.",
                    s.id
                )
                .unwrap();
            }
        }
        if end + coverage.len() <= available {
            citation["truncated"] = json!(truncated);
            citation["includedChars"] = json!(included);
            citation["totalChars"] = json!(total);
            return Ok((
                format!("{label}{coverage}{OPEN}{excerpt}{CLOSE}{question}"),
                citation,
            ));
        }
        end = content.floor_char_boundary(available.saturating_sub(coverage.len()));
    }
}

fn message_history(message: Message) -> Vec<RigMessage> {
    match message.role {
        MessageRole::User => {
            let content = message
                .parts
                .0
                .into_iter()
                .filter_map(|part| match part {
                    MessagePart::Text { text } => Some(rig::message::UserContent::text(text)),
                    _ => None,
                })
                .collect::<Vec<_>>();
            if content.is_empty() {
                Vec::new()
            } else {
                vec![RigMessage::User { content }]
            }
        }
        MessageRole::Assistant => assistant_history(message.parts.0),
    }
}

/// Rebuilds provider history, placing tool results between the assistant turn
/// that requested them and any text/reasoning produced afterwards.
fn assistant_history(parts: Vec<MessagePart>) -> Vec<RigMessage> {
    let mut history = Vec::new();
    let mut assistant = Vec::new();
    let mut results = Vec::new();

    for part in parts {
        match part {
            MessagePart::Text { text } if !text.is_empty() => {
                if !results.is_empty() {
                    flush_assistant_turn(&mut history, &mut assistant, &mut results);
                }
                assistant.push(AssistantContent::text(text));
            }
            MessagePart::Reasoning { text } if !text.is_empty() => {
                if !results.is_empty() {
                    flush_assistant_turn(&mut history, &mut assistant, &mut results);
                }
                assistant.push(AssistantContent::reasoning(text));
            }
            // Never replay a cancelled call for which we didn't receive a result.
            MessagePart::Tool {
                id,
                name,
                arguments,
                result: Some(text),
                is_error,
            } => {
                if name == "selected_source" || name.starts_with("project_") {
                    continue;
                }
                let Ok(name) = ToolName::new(name) else {
                    continue;
                };
                let call = RigToolCall::from_wire(id, ToolFunction::parse(name, &arguments));
                let mut result = call.result(vec![ToolResultContent::text(text)]);
                result.is_error = is_error;
                assistant.push(AssistantContent::ToolCall(call));
                results.push(result);
            }
            _ => {}
        }
    }
    flush_assistant_turn(&mut history, &mut assistant, &mut results);
    history
}

fn flush_assistant_turn(
    history: &mut Vec<RigMessage>,
    assistant: &mut Vec<AssistantContent>,
    results: &mut Vec<RigToolResult>,
) {
    if !assistant.is_empty() {
        history.push(RigMessage::Assistant(AssistantMessage::new(
            std::mem::take(assistant),
        )));
    }
    if !results.is_empty() {
        history.push(RigMessage::tool_results(std::mem::take(results)));
    }
}

/// Titles a fresh conversation after its first user message and bumps `updated_at`.
async fn auto_title(
    db: &Db,
    conv: crate::db::models::Conversation,
    text: &str,
    is_first: bool,
    channel: &Channel<StreamEvent>,
) -> AppResult<()> {
    if is_first && conv.title == repo::DEFAULT_TITLE {
        let title = make_title(text);
        if !title.is_empty() {
            repo::set_conversation_title(db, &conv.id, title.clone()).await?;
            let _ = channel.send(StreamEvent::TitleUpdated { title });
            return Ok(());
        }
    }
    repo::touch_conversation(db, &conv.id).await
}

/// First ~48 chars, whitespace collapsed, with an ellipsis when cut.
fn make_title(text: &str) -> String {
    let mut title = crate::text::collapse_whitespace(text);
    if let Some((cut, _)) = title.char_indices().nth(TITLE_MAX_CHARS) {
        title.truncate(cut);
        title.truncate(title.trim_end().len());
        title.push('…');
    }
    title
}

#[cfg(test)]
mod tests {
    use rig::message::UserContent;

    use super::*;

    #[tokio::test]
    async fn excerpts_share_parent_and_child_offsets_with_read_section() {
        use crate::db::models::{Book, BookSection};
        let mut db = crate::db::open_url("sqlite::memory:").await.unwrap();
        assert!(!LibraryScope::All.has_books(&db).await.unwrap());
        Book::create()
            .id("b")
            .title("Book")
            .file_name("b.pdf")
            .page_count(9)
            .created_at(0)
            .updated_at(0)
            .exec(&mut db)
            .await
            .unwrap();
        assert!(!LibraryScope::Selected {
            books: vec!["missing".into()]
        }
        .has_books(&db)
        .await
        .unwrap());
        let scope = LibraryScope::Selected {
            books: vec!["b".into()],
        };
        assert!(scope.has_books(&db).await.unwrap());
        for (id, parent, page, text) in [
            ("s", None, 1_i64, String::new()),
            ("a", Some("s"), 3, "é".repeat(700)),
            ("b", Some("s"), 7, "last".into()),
        ] {
            BookSection::create()
                .id(id)
                .book_id("b")
                .parent_id(parent.map(str::to_owned))
                .position(page)
                .depth(i64::from(parent.is_some()))
                .title(id)
                .start_page(page)
                .end_page(9)
                .char_count(text.chars().count() as i64)
                .text(text)
                .page_starts(Some(toasty::Json(vec![(0, page as usize)])))
                .exec(&mut db)
                .await
                .unwrap();
        }
        let source = || StudySource::Section { id: "s".into() };
        let (prompt, citation) = attach_source(&db, &scope, source(), "Explain", 600, true)
            .await
            .unwrap();
        assert!(prompt.len() <= 600);
        assert!(prompt.contains("Excerpt only"));
        assert_eq!(citation["truncated"], true);
        assert_eq!(citation["startPage"], 3);
        assert_eq!(citation["endPage"], 3);
        let excerpt = prompt
            .split_once("<source>\n")
            .unwrap()
            .1
            .split_once("\n</source>")
            .unwrap()
            .0;
        assert!(prompt.contains(&format!("offset={}", excerpt.chars().count())));
        assert_eq!(citation["includedChars"], excerpt.chars().count());
        let (prompt, citation) = attach_source(&db, &scope, source(), "Explain", 2000, false)
            .await
            .unwrap();
        assert!(prompt.contains("Full section text"));
        assert!(prompt.contains("last\n</source>"));
        assert_eq!(citation["truncated"], false);
        assert_eq!(citation["endPage"], 7);
        assert_eq!(citation["totalChars"], 706);
    }

    #[tokio::test]
    async fn notes_must_have_saved_text_and_disclose_partial_coverage() {
        use crate::db::models::{Book, Note};
        let mut db = crate::db::open_url("sqlite::memory:").await.unwrap();
        Book::create()
            .id("b")
            .title("Book")
            .file_name("b.pdf")
            .page_count(1)
            .created_at(0)
            .updated_at(0)
            .exec(&mut db)
            .await
            .unwrap();
        for (id, status, content) in [
            ("live", NoteStatus::Generating, "writing".into()),
            ("blank", NoteStatus::Done, " \n ".into()),
            ("saved", NoteStatus::Done, "é".repeat(500)),
        ] {
            Note::create()
                .id(id)
                .book_id("b")
                .title("Notes")
                .content(content)
                .section_ids(toasty::Json(Vec::<String>::new()))
                .status(status)
                .created_at(0)
                .updated_at(0)
                .exec(&mut db)
                .await
                .unwrap();
            let result = attach_source(
                &db,
                &LibraryScope::All,
                StudySource::Note { id: id.into() },
                "Explain",
                400,
                true,
            )
            .await;
            if id == "saved" {
                let (prompt, citation) = result.unwrap();
                assert!(prompt.contains("of 500 characters"));
                assert!(!prompt.contains("read_section"));
                assert_eq!(citation["truncated"], true);
                assert_eq!(citation["noteId"], "saved");
            } else {
                assert!(matches!(result, Err(AppError::Invalid(_))));
            }
        }
    }

    #[test]
    fn model_sees_only_action_summaries_with_an_attached_project() {
        let mut parts = vec![MessagePart::Tool {
            id: "t".into(),
            name: "project_edit".into(),
            arguments: r#"{"new":"private"}"#.into(),
            result: Some(r#"{"path":"index.html","status":"applied","applied":true}"#.into()),
            is_error: false,
        }];
        let mut detached = parts.clone();
        filter_history(&mut detached, false, true);
        assert!(detached.is_empty());
        filter_history(&mut parts, true, false);
        let history = format!("{:?}", assistant_history(parts));
        assert!(history.contains("Edited") && history.contains("index.html"));
        assert!(!history.contains("private"));
    }

    #[test]
    fn project_calls_and_results_stay_out_of_future_turns() {
        let history = assistant_history(vec![MessagePart::Tool {
            id: "edit".into(),
            name: "project_edit".into(),
            arguments: r#"{"old":"private"}"#.into(),
            result: Some(
                r#"{"path":"secret","status":"applied","applied":true,"after":"private"}"#.into(),
            ),
            is_error: false,
        }]);
        assert!(history.is_empty());
    }

    #[test]
    fn replays_ordered_tool_calls_and_results() {
        let mut record = RunRecord::default();
        record.push(&StreamEvent::TextDelta {
            text: "before".into(),
        });
        record.push(&StreamEvent::ToolCall {
            id: "t1".into(),
            name: "lookup".into(),
            arguments: r#"{"query":"x"}"#.into(),
        });
        record.push(&StreamEvent::ToolResult {
            id: "t1".into(),
            result: "found".into(),
            is_error: false,
        });
        record.push(&StreamEvent::TextDelta {
            text: "after".into(),
        });
        let history = assistant_history(record.parts);

        assert_eq!(history.len(), 3);
        let RigMessage::Assistant(before) = &history[0] else {
            panic!("expected assistant tool turn");
        };
        assert_eq!(before.content.len(), 2);
        assert!(matches!(
            &before.content[0],
            AssistantContent::Text(text) if text.text == "before"
        ));
        let AssistantContent::ToolCall(call) = &before.content[1] else {
            panic!("expected tool call");
        };
        assert_eq!(call.id.to_string(), "t1");
        assert_eq!(call.function.name.as_str(), "lookup");
        assert_eq!(call.function.arguments["query"], "x");

        let RigMessage::User { content } = &history[1] else {
            panic!("expected tool result turn");
        };
        assert_eq!(content.len(), 1);
        let UserContent::ToolResult(result) = &content[0] else {
            panic!("expected tool result");
        };
        assert_eq!(result.call.to_string(), "t1");
        assert_eq!(result.name.as_str(), "lookup");
        assert_eq!(result.content, vec![ToolResultContent::text("found")]);
        assert!(!result.is_error);

        let RigMessage::Assistant(after) = &history[2] else {
            panic!("expected final assistant turn");
        };
        assert_eq!(after.content.len(), 1);
        assert!(matches!(
            &after.content[0],
            AssistantContent::Text(text) if text.text == "after"
        ));
    }

    #[test]
    fn replays_reasoning_and_failed_tools_in_order() {
        let history = assistant_history(vec![
            MessagePart::Reasoning {
                text: "thinking".into(),
            },
            MessagePart::Tool {
                id: "t1".into(),
                name: "lookup".into(),
                arguments: "{}".into(),
                result: Some("not found".into()),
                is_error: true,
            },
            MessagePart::Text {
                text: "answer".into(),
            },
        ]);

        assert_eq!(history.len(), 3);
        let RigMessage::Assistant(call_turn) = &history[0] else {
            panic!("expected assistant tool turn");
        };
        assert_eq!(call_turn.content.len(), 2);
        assert!(matches!(
            &call_turn.content[0],
            AssistantContent::Reasoning(reasoning) if reasoning.text == "thinking"
        ));
        assert!(matches!(
            &call_turn.content[1],
            AssistantContent::ToolCall(_)
        ));

        let RigMessage::User { content } = &history[1] else {
            panic!("expected tool result turn");
        };
        let UserContent::ToolResult(result) = &content[0] else {
            panic!("expected tool result");
        };
        assert!(result.is_error);

        let RigMessage::Assistant(answer) = &history[2] else {
            panic!("expected final assistant turn");
        };
        assert_eq!(answer.content.len(), 1);
        assert!(matches!(
            &answer.content[0],
            AssistantContent::Text(text) if text.text == "answer"
        ));
    }

    #[test]
    fn titles_collapse_whitespace_and_cut_on_char_boundaries() {
        assert_eq!(make_title("  hello \n  world "), "hello world");
        let long = "é".repeat(60);
        assert_eq!(
            make_title(&long),
            format!("{}…", "é".repeat(TITLE_MAX_CHARS))
        );
    }

    #[test]
    fn unfinished_calls_do_not_hide_partial_reasoning_or_text() {
        let history = assistant_history(vec![
            MessagePart::Reasoning {
                text: "thinking".into(),
            },
            MessagePart::Tool {
                id: "unfinished".into(),
                name: "lookup".into(),
                arguments: "{}".into(),
                result: None,
                is_error: false,
            },
            MessagePart::Text {
                text: "answer".into(),
            },
        ]);
        assert_eq!(history.len(), 1);
        let RigMessage::Assistant(assistant) = &history[0] else {
            panic!("expected assistant turn");
        };
        assert_eq!(assistant.content.len(), 2);
        assert!(matches!(
            &assistant.content[0],
            AssistantContent::Reasoning(reasoning) if reasoning.text == "thinking"
        ));
        assert!(matches!(
            &assistant.content[1],
            AssistantContent::Text(text) if text.text == "answer"
        ));
    }
}
