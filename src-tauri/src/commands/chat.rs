use serde::{Deserialize, Serialize};
use specta::Type;

use crate::ai;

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
pub async fn send_message(message: Message) {
    match ai::ai::stream_response().await {
        Ok(resp) => println!("Message has been recieved: {resp:#?}"),
        Err(err) => eprintln!("{}", err),
    }

    println!("Message has been recieved: {message:#?}");
}
