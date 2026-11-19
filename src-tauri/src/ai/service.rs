//! Streams an agent run to the frontend as [`StreamEvent`]s.

use futures::StreamExt;
use rig::agent::{AgentBuilder, MultiTurnStreamItem};
use rig::completion::Message;
use rig::message::{AssistantContent, ToolResultContent};
use rig::streaming::{Item, StreamEvent as Rig};
use tauri::ipc::Channel;

use super::cancel::CancelFlag;
use super::library;
use super::provider::{self, Connection};
use super::record::RunRecord;
use super::StreamEvent;
use crate::db::repo::{self, now_ms};
use crate::error::{AppError, AppResult};
use toasty::Db;

const MAX_TURNS: usize = 10;

/// Streams one agent run. `history` is every earlier turn; `prompt` is the new
/// user message. Every forwarded event is also folded into `record`, so the
/// caller can persist partial output after a cancel or a mid-stream failure.
///
/// Cancelling drops the provider stream, which aborts the HTTP request even
/// while the model is still thinking and has not produced a token yet.
#[allow(clippy::too_many_arguments)]
pub async fn stream_response(
    db: &Db,
    connection: &Connection,
    model: &str,
    history: Vec<Message>,
    prompt: String,
    cancel: &CancelFlag,
    channel: &Channel<StreamEvent>,
    record: &mut RunRecord,
) -> AppResult<()> {
    let has_books = !repo::all_books(db).await?.is_empty();
    let mut builder = AgentBuilder::new(provider::connect(connection, model)?)
        .preamble(preamble(now_ms(), has_books));
    if has_books {
        builder = library::add_tools(builder, db.clone());
    }
    let agent = builder.build();

    let mut stream = agent
        .prompt(prompt)
        .history(history)
        .max_turns(MAX_TURNS)
        .stream();

    loop {
        let item = tokio::select! {
            biased;
            () = cancel.cancelled() => return Ok(()),
            item = stream.next() => item,
        };
        let Some(item) = item else { return Ok(()) };
        let item = item.map_err(|e| AppError::Provider(e.to_string()))?;
        if let Some(event) = map_item(item) {
            record.push(&event);
            channel.send(event).map_err(|_| AppError::ChannelClosed)?;
        }
    }
}

fn preamble(now_ms: i64, has_books: bool) -> String {
    let mut prompt = format!(
        "You are Pippo, a helpful assistant in a desktop app. Answer in Markdown. \
         Today's date is {} (UTC).",
        utc_date(now_ms)
    );
    if has_books {
        prompt.push_str(
            " The user's book library is available through list_books, book_outline, \
             read_section and search_books. Use these tools when the question can be answered \
             from their books; cite the book, section and page range you used.",
        );
    }
    prompt
}

/// `YYYY-MM-DD` for a Unix millisecond timestamp (Howard Hinnant's civil-from-days).
fn utc_date(ms: i64) -> String {
    let z = ms.div_euclid(86_400_000) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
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
