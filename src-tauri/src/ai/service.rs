//! Streams an agent run to the frontend as [`StreamEvent`]s.

use futures::StreamExt;
use rig::agent::{AgentBuilder, MultiTurnStreamItem};
use rig::completion::Message;
use rig::message::ToolResultContent;
use rig::streaming::{Item, PartKind, StreamEvent as Rig};
use tauri::ipc::Channel;

use super::cancel::{CancelFlag, CancelHook};
use super::record::RunRecord;
use super::{provider, tools, StreamEvent};
use crate::db::models::AiConfig;
use crate::error::{AppError, AppResult};

const PREAMBLE: &str = "You are a helpful assistant.";
const MAX_TURNS: usize = 10;

#[derive(Default)]
pub struct AiService;

impl AiService {
    /// `history` is every earlier turn; `prompt` is the new user message.
    pub async fn stream_response(
        &self,
        config: &AiConfig,
        history: Vec<Message>,
        prompt: String,
        cancel: CancelFlag,
        channel: &Channel<StreamEvent>,
        record: &mut RunRecord,
    ) -> AppResult<()> {
        let model = provider::connect(config)?;
        let agent = AgentBuilder::new(model)
            .preamble(PREAMBLE)
            .tool(tools::GetPackage)
            .build();

        let mut stream = agent
            .prompt(prompt)
            .history(history)
            .max_turns(MAX_TURNS)
            .add_hook(CancelHook(cancel))
            .stream();

        while let Some(item) = stream.next().await {
            let item = item.map_err(|e| AppError::Provider(e.to_string()))?;
            if let Some(event) = map_item(item) {
                record.push(&event);
                channel.send(event).map_err(|_| AppError::ChannelClosed)?;
            }
        }
        Ok(())
    }
}

fn map_item(item: MultiTurnStreamItem) -> Option<StreamEvent> {
    Some(match item {
        MultiTurnStreamItem::StreamAssistantItem(Item::Event(ev)) => match ev {
            Rig::Text { text, .. } => StreamEvent::TextDelta { text },
            Rig::Reasoning { text, .. } => StreamEvent::ReasoningDelta { text },
            Rig::End { content, part } if is_reasoning_end(&content) => {
                let _ = part;
                StreamEvent::ReasoningDone
            }
            Rig::Start { kind: PartKind::Reasoning, .. } => return None,
            _ => return None,
        },
        MultiTurnStreamItem::ToolCall { tool_call } => StreamEvent::ToolCall {
            id: tool_call.id.to_string(),
            name: tool_call.function.name.to_string(),
            arguments: serde_json::Value::Object(tool_call.function.arguments).to_string(),
        },
        MultiTurnStreamItem::ToolResult { tool_result } => StreamEvent::ToolResult {
            id: tool_result.call.to_string(),
            is_error: tool_result.is_error,
            result: tool_result
                .content
                .iter()
                .map(|c| match c {
                    ToolResultContent::Text(t) => t.text.clone(),
                    ToolResultContent::Image(_) => "[image]".to_string(),
                    ToolResultContent::Json { value } => value.to_string(),
                })
                .collect::<Vec<_>>()
                .join("\n"),
        },
        _ => return None,
    })
}

fn is_reasoning_end(content: &rig::message::AssistantContent) -> bool {
    matches!(content, rig::message::AssistantContent::Reasoning(_))
}
