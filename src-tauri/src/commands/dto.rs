//! Wire types for conversations and messages, plus model mapping.

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::db::models::{Conversation, StoredMessage};

/// Provider-native model id, no vendor prefix: "gpt-5.5", "claude-sonnet-4-5",
/// "anthropic/claude-sonnet-4.5" (OpenRouter).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ModelRef {
    pub provider_id: String,
    pub model: String,
}

/// A conversation as shown in the chat list.
#[derive(Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ConversationDto {
    pub id: String,
    pub title: String,
    pub pinned: bool,
    /// Unix milliseconds.
    pub created_at: f64,
    /// Unix milliseconds.
    pub updated_at: f64,
    pub model: Option<ModelRef>,
}

/// A persisted message.
#[derive(Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct MessageDto {
    pub id: String,
    pub conversation_id: String,
    pub role: String,
    pub content: String,
    pub reasoning: Option<String>,
    /// Legacy tool-array JSON or the current ordered text/reasoning/tool-parts envelope.
    pub tool_calls: Option<String>,
    pub created_at: f64,
}

impl From<Conversation> for ConversationDto {
    fn from(c: Conversation) -> Self {
        Self {
            id: c.id,
            title: c.title,
            pinned: c.pinned,
            created_at: c.created_at as f64,
            updated_at: c.updated_at as f64,
            model: c
                .model_provider_id
                .zip(c.model)
                .map(|(provider_id, model)| ModelRef { provider_id, model }),
        }
    }
}

impl From<StoredMessage> for MessageDto {
    fn from(m: StoredMessage) -> Self {
        Self {
            id: m.id,
            conversation_id: m.conversation_id,
            role: m.role,
            content: m.content,
            reasoning: m.reasoning,
            tool_calls: m.tool_calls,
            created_at: m.created_at as f64,
        }
    }
}
