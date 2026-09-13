use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{ipc::Channel, State};
use toasty::Db;

use crate::ai::{ai::AiService, StreamEvent};

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    User,
    Assistant,
    System,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct Message {
    pub content: String,
    pub role: Role,
    pub tokens: Option<u32>,
    pub parts: Vec<String>,
}

#[tauri::command]
#[specta::specta]
pub async fn send_message(
    message: Message,
    channel: Channel<StreamEvent>,
    db: State<'_, Db>,
    ai: State<'_, AiService>,
) -> Result<(), String> {
    ai.stream_response(message.content, channel, db.inner().clone())
        .await
        .map_err(|err| err.to_string())
}
