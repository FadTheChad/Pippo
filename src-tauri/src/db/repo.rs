//! Small query helpers over the models.

use std::time::{SystemTime, UNIX_EPOCH};

use toasty::Db;

use super::models::{Conversation, StoredMessage};
use crate::error::{AppError, AppResult};

/// Default title for fresh conversations.
pub const DEFAULT_TITLE: &str = "New chat";

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

pub async fn all_conversations(db: &Db) -> AppResult<Vec<Conversation>> {
    let mut db = db.clone();
    Ok(Conversation::all().exec(&mut db).await?)
}

pub async fn all_messages(db: &Db) -> AppResult<Vec<StoredMessage>> {
    let mut db = db.clone();
    Ok(StoredMessage::all().exec(&mut db).await?)
}

pub async fn get_conversation(db: &Db, id: &str) -> AppResult<Conversation> {
    let mut db = db.clone();
    Conversation::filter_by_id(id)
        .first()
        .exec(&mut db)
        .await?
        .ok_or_else(|| AppError::NotFound("conversation".into()))
}

pub async fn create_conversation(db: &Db) -> AppResult<Conversation> {
    let mut db = db.clone();
    let now = now_ms();
    Ok(Conversation::create()
        .id(new_id())
        .title(DEFAULT_TITLE)
        .pinned(false)
        .created_at(now)
        .updated_at(now)
        .exec(&mut db)
        .await?)
}

/// Messages of a conversation, oldest first.
pub async fn messages(db: &Db, conversation_id: &str) -> AppResult<Vec<StoredMessage>> {
    let mut db = db.clone();
    let mut msgs = StoredMessage::filter_by_conversation_id(conversation_id)
        .exec(&mut db)
        .await?;
    msgs.sort_by_key(|m| m.created_at);
    Ok(msgs)
}

pub async fn add_message(
    db: &Db,
    id: String,
    conversation_id: &str,
    role: &str,
    content: String,
    reasoning: Option<String>,
    tool_calls: Option<String>,
) -> AppResult<StoredMessage> {
    let mut db = db.clone();
    Ok(StoredMessage::create()
        .id(id)
        .conversation_id(conversation_id)
        .role(role)
        .content(content)
        .reasoning(reasoning)
        .tool_calls(tool_calls)
        .created_at(now_ms())
        .exec(&mut db)
        .await?)
}

/// Sets `updated_at` to now.
pub async fn touch_conversation(db: &Db, id: &str) -> AppResult<()> {
    let mut conv = get_conversation(db, id).await?;
    let mut db = db.clone();
    conv.update().updated_at(now_ms()).exec(&mut db).await?;
    Ok(())
}
