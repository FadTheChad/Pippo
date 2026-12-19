//! Streams an agent run to the frontend as [`StreamEvent`]s.

use rig::agent::{AgentBuilder, MultiTurnStreamItem};
use rig::completion::Message;
use rig::message::{AssistantContent, ToolResultContent};
use rig::streaming::{Item, StreamEvent as Rig};
use tauri::ipc::Channel;

use super::library;
use super::message_parts::RunRecord;
use super::provider::{self, Connection};
use crate::db::repo::{self, now_ms};
use crate::error::{AppError, AppResult};
use crate::runs::{self, CancelFlag, Completion, StreamEvent};
use toasty::Db;

const MAX_TURNS: usize = 10;

pub struct ChatPrompt<'a> {
    pub db: &'a Db,
    pub connection: &'a Connection,
    pub model: &'a str,
    pub history: Vec<Message>,
    pub prompt: String,
    pub scope: library::LibraryScope,
    pub tool_budget: usize,
    pub attached: Option<serde_json::Value>,
}

/// Fold events into the partial reply before forwarding them to the frontend.
pub async fn stream_response(
    input: ChatPrompt<'_>,
    cancel: &CancelFlag,
    channel: &Channel<StreamEvent>,
    record: &mut RunRecord,
) -> AppResult<Completion> {
    let ChatPrompt {
        db,
        connection,
        model,
        history,
        prompt,
        scope,
        tool_budget,
        attached,
    } = input;
    if let Some(source) = attached {
        let id = repo::new_id();
        for event in [
            StreamEvent::ToolCall {
                id: id.clone(),
                name: "selected_source".into(),
                arguments: "{}".into(),
            },
            StreamEvent::ToolResult {
                id,
                result: source.to_string(),
                is_error: false,
            },
        ] {
            record.push(&event);
            channel.send(event).map_err(|_| AppError::ChannelClosed)?;
        }
    }
    let has_books = tool_budget > 0;
    let mut builder = AgentBuilder::new(provider::connect(connection, model)?)
        .preamble(preamble(now_ms(), has_books));
    if has_books {
        builder = library::add_tools(builder, db.clone(), scope, tool_budget);
    }
    let agent = builder.build();

    let stream = agent
        .prompt(prompt)
        .history(history)
        .max_turns(MAX_TURNS)
        .stream();

    runs::consume(cancel, stream, |item| {
        if let Some(event) = map_item(item) {
            record.push(&event);
            channel.send(event).map_err(|_| AppError::ChannelClosed)?;
        }
        Ok(())
    })
    .await
}

fn preamble(now_ms: i64, has_books: bool) -> String {
    let mut prompt = format!(
        "You are Pippo, a helpful assistant in a desktop app. Answer in Markdown. \
         Today's date is {} (UTC). Write math as LaTeX: $...$ inline and $$...$$ on \
         their own lines for display; escape a literal dollar sign as \\$.",
        utc_date(now_ms)
    );
    if has_books {
        prompt.push_str(
            " The user's book library is available through list_books, book_outline, \
             read_section and search_books. Use these tools when the question can be answered \
             from their books; cite the book, section and page range you used. Truncated results \
             are incomplete: use nextOffset to continue where needed, or state the coverage limits.",
        );
    }
    prompt
}

fn utc_date(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .unwrap_or_default()
        .format("%Y-%m-%d")
        .to_string()
}

fn map_item(item: MultiTurnStreamItem) -> Option<StreamEvent> {
    match item {
        MultiTurnStreamItem::StreamAssistantItem(Item::Event(event)) => match event {
            Rig::Text { text, .. } if !text.is_empty() => Some(StreamEvent::TextDelta { text }),
            Rig::Reasoning { text, .. } if !text.is_empty() => {
                Some(StreamEvent::ReasoningDelta { text })
            }
            Rig::End {
                content: AssistantContent::Reasoning(_),
                ..
            } => Some(StreamEvent::ReasoningDone),
            _ => None,
        },
        MultiTurnStreamItem::ToolCall { tool_call } => Some(StreamEvent::ToolCall {
            id: tool_call.id.to_string(),
            name: tool_call.function.name.to_string(),
            arguments: serde_json::Value::Object(tool_call.function.arguments).to_string(),
        }),
        MultiTurnStreamItem::ToolResult { tool_result } => Some(StreamEvent::ToolResult {
            id: tool_result.call.to_string(),
            is_error: tool_result.is_error,
            result: tool_result
                .content
                .iter()
                .map(|content| match content {
                    ToolResultContent::Text(t) => t.text.clone(),
                    ToolResultContent::Image(_) => "[image]".to_string(),
                    ToolResultContent::Json { value } => value.to_string(),
                })
                .collect::<Vec<_>>()
                .join("\n"),
        }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_utc_dates() {
        assert_eq!(utc_date(0), "1970-01-01");
        assert_eq!(utc_date(951_782_400_000), "2000-02-29");
        assert_eq!(utc_date(1_795_046_399_999), "2026-11-18");
        assert_eq!(utc_date(-1), "1969-12-31");
    }
}
