use serde::{Deserialize, Serialize};
use specta::Type;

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
    pub parts: Vec<String>
}

#[tauri::command]
#[specta::specta]
pub fn send_message(message: Message) {
    println!("Message has been recieved: {message:#?}");
}