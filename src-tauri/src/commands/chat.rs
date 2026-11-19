use rig::completion::Message as RigMessage;
use rig::message::{
    AssistantContent, AssistantMessage, ToolCall as RigToolCall, ToolFunction, ToolName,
    ToolResult as RigToolResult, ToolResultContent,
};
use serde::Deserialize;
use specta::Type;
use tauri::{ipc::Channel, State};
use toasty::Db;

use super::dto::ModelRef;
use super::providers;
use crate::ai::cancel::{CancelFlag, CancelRegistry};
use crate::ai::record::{stored_parts, RunRecord, StoredPart, ToolPart};
use crate::ai::{service, StreamEvent};
use crate::db::models::StoredMessage;
use crate::db::repo;
use crate::error::{AppError, AppResult};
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
) -> AppResult<()> {
    let run_guard = registry.register(&request.request_id);
    let result = run(request, &channel, &db, &secrets, &run_guard.flag).await;
    let cancelled = run_guard.flag.is_cancelled();
    drop(run_guard);

    let event = match &result {
        Ok(()) if cancelled => StreamEvent::Cancelled,
        Ok(()) => StreamEvent::Done,
        Err(err) => StreamEvent::Error {
            kind: err.kind().to_string(),
            message: err.to_string(),
        },
    };
    let _ = channel.send(event);
    result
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
    cancel: &CancelFlag,
) -> AppResult<()> {
    let SendMessage {
        conversation_id,
        text,
        user_message_id,
        assistant_message_id,
        model,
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

    let messages = repo::messages(db, conversation_id).await?;
    let is_first = messages.is_empty();
    let history: Vec<RigMessage> = messages.into_iter().flat_map(message_history).collect();

    repo::add_message(
        db,
        user_message_id,
        conversation_id,
        "user",
        text.clone(),
        None,
        None,
    )
    .await?;
    auto_title(db, conv, &text, is_first, channel).await?;

    let mut record = RunRecord::default();
    let result = service::stream_response(
        db,
        &connection,
        &model.model,
        history,
        text,
        cancel,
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

    // Keep whatever was produced, even on cancel or mid-stream failure.
    let reasoning = record.reasoning();
    let tool_calls = record.tool_calls_json();
    if !record.text.is_empty() || reasoning.is_some() || tool_calls.is_some() {
        repo::add_message(
            db,
            assistant_message_id,
            conversation_id,
            "assistant",
            record.text.clone(),
            reasoning,
            tool_calls,
        )
        .await?;
    }
    repo::touch_conversation(db, conversation_id).await?;
    result
}

fn message_history(message: StoredMessage) -> Vec<RigMessage> {
    match message.role.as_str() {
        "user" => vec![RigMessage::user(message.content)],
        "assistant" => assistant_history(
            &message.content,
            message.reasoning.as_deref(),
            message.tool_calls.as_deref(),
        ),
        _ => Vec::new(),
    }
}

/// Rebuilds provider history, placing tool results between the assistant turn
/// that requested them and any text/reasoning produced afterwards.
fn assistant_history(
    content: &str,
    reasoning: Option<&str>,
    tool_calls: Option<&str>,
) -> Vec<RigMessage> {
    let mut history = Vec::new();
    let mut assistant = Vec::new();
    let mut results = Vec::new();

    for part in stored_parts(content, reasoning, tool_calls) {
        match part {
            StoredPart::Text { text } if !text.is_empty() => {
                if !results.is_empty() {
                    flush_assistant_turn(&mut history, &mut assistant, &mut results);
                }
                assistant.push(AssistantContent::text(text));
            }
            StoredPart::Reasoning { text } if !text.is_empty() => {
                if !results.is_empty() {
                    flush_assistant_turn(&mut history, &mut assistant, &mut results);
                }
                assistant.push(AssistantContent::reasoning(text));
            }
            StoredPart::Tool(tool) => {
                // A cancelled run can persist a call before its result. An
                // unresolved call cannot be replayed as a completed tool turn.
                if let Some((call, result)) = replay_tool(tool) {
                    assistant.push(call);
                    results.push(result);
                }
            }
            _ => {}
        }
    }
    flush_assistant_turn(&mut history, &mut assistant, &mut results);
    history
}

fn replay_tool(tool: ToolPart) -> Option<(AssistantContent, RigToolResult)> {
    let result_text = tool.result?;
    let name = ToolName::new(tool.name).ok()?;
    let call = RigToolCall::from_wire(tool.id, ToolFunction::parse(name, &tool.arguments));
    let mut result = call.result(vec![ToolResultContent::text(result_text)]);
    result.is_error = tool.is_error;
    Some((AssistantContent::ToolCall(call), result))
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
    mut conv: crate::db::models::Conversation,
    text: &str,
    is_first: bool,
    channel: &Channel<StreamEvent>,
) -> AppResult<()> {
    let mut db = db.clone();
    let now = repo::now_ms();
    if is_first && conv.title == repo::DEFAULT_TITLE {
        let title = make_title(text);
        if !title.is_empty() {
            conv.update()
                .title(title.clone())
                .updated_at(now)
                .exec(&mut db)
                .await?;
            let _ = channel.send(StreamEvent::TitleUpdated { title });
            return Ok(());
        }
    }
    conv.update().updated_at(now).exec(&mut db).await?;
    Ok(())
}

/// First ~48 chars, whitespace collapsed, with an ellipsis when cut.
fn make_title(text: &str) -> String {
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.chars().count() <= TITLE_MAX_CHARS {
        return collapsed;
    }
    let cut: String = collapsed.chars().take(TITLE_MAX_CHARS).collect();
    format!("{}…", cut.trim_end())
}

#[cfg(test)]
mod tests {
    use rig::message::UserContent;

    use super::*;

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
        let reasoning = record.reasoning();
        let tool_calls = record.tool_calls_json();

        let history = assistant_history(&record.text, reasoning.as_deref(), tool_calls.as_deref());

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
    fn replays_legacy_tools_without_duplicating_legacy_columns() {
        let raw = r#"[{"id":"t1","name":"lookup","arguments":"{}","result":"ok","isError":true}]"#;
        let history = assistant_history("answer", Some("thinking"), Some(raw));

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
    fn malformed_payload_keeps_legacy_text_history() {
        let history = assistant_history("answer", Some("thinking"), Some("not json"));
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
