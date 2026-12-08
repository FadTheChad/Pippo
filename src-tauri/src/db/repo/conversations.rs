use super::{like_contains, new_id, now_ms, required, run};
use crate::db::models::{Conversation, Message, MessagePart, MessageRole};
use crate::error::AppResult;
use toasty::{schema::Load, stmt::Type, Db, Json};

/// Default title for fresh conversations.
pub const DEFAULT_TITLE: &str = "New chat";

/// Every conversation, pinned first, then most recently updated.
pub async fn list_conversations(db: &Db) -> AppResult<Vec<Conversation>> {
    let f = Conversation::fields();
    run(
        db,
        Conversation::all().order_by((f.pinned().desc(), f.updated_at().desc())),
    )
    .await
}

/// Match titles and visible text parts (not reasoning, tool data or JSON keys).
pub async fn search_conversations(db: &Db, needle: &str) -> AppResult<Vec<Conversation>> {
    let rows = toasty::sql::query(
        r"SELECT c.id, c.title, c.pinned, c.created_at, c.updated_at,
                c.model_provider_id, c.model FROM conversations c
            WHERE c.title LIKE ?1 ESCAPE '\' OR EXISTS (
                SELECT 1 FROM messages m, json_each(m.parts) part
                WHERE m.conversation_id = c.id AND part.value ->> '$.type' = 'text'
                AND part.value ->> '$.text' LIKE ?1 ESCAPE '\')
            ORDER BY c.pinned DESC, c.updated_at DESC",
    )
    .bind(like_contains(needle))
    .column_types([
        Type::String,
        Type::String,
        Type::Bool,
        Type::I64,
        Type::I64,
        Type::String,
        Type::String,
    ])
    .exec(&mut db.clone())
    .await?;
    Ok(rows
        .into_iter()
        .map(Conversation::load)
        .collect::<toasty::Result<_>>()?)
}

pub async fn get_conversation(db: &Db, id: &str) -> AppResult<Conversation> {
    required(db, Conversation::filter_by_id(id).first(), "conversation").await
}

pub async fn create_conversation(db: &Db) -> AppResult<Conversation> {
    let now = now_ms();
    run(
        db,
        Conversation::create()
            .id(new_id())
            .title(DEFAULT_TITLE)
            .pinned(false)
            .created_at(now)
            .updated_at(now),
    )
    .await
}

pub async fn list_messages(db: &Db, conversation_id: &str) -> AppResult<Vec<Message>> {
    run(
        db,
        Message::filter_by_conversation_id(conversation_id)
            .order_by(Message::fields().created_at().asc()),
    )
    .await
}

/// Deletes a conversation and all of its messages atomically.
pub async fn delete_conversation(db: &Db, id: &str) -> AppResult<()> {
    super::transaction(db, async move |tx| {
        Message::filter_by_conversation_id(id)
            .delete()
            .exec(tx)
            .await?;
        Conversation::filter_by_id(id).delete().exec(tx).await?;
        Ok(())
    })
    .await
}

/// Deletes `message_id` and every later message in the conversation atomically.
/// A message ID that does not belong to the conversation is a no-op.
pub async fn delete_messages_from(
    db: &Db,
    conversation_id: &str,
    message_id: &str,
) -> AppResult<()> {
    super::transaction(db, async move |tx| {
        let target = Message::filter_by_id(message_id)
            .first()
            .exec(tx)
            .await?
            .filter(|m| m.conversation_id == conversation_id);

        if let Some(target) = target {
            let fields = Message::fields();
            Message::filter(
                fields
                    .conversation_id()
                    .eq(conversation_id)
                    .and(fields.created_at().ge(target.created_at)),
            )
            .delete()
            .exec(tx)
            .await?;
        }

        Ok(())
    })
    .await
}

pub async fn add_message(
    db: &Db,
    id: String,
    conversation_id: &str,
    role: MessageRole,
    parts: Vec<MessagePart>,
) -> AppResult<()> {
    run(
        db,
        Message::create()
            .id(id)
            .conversation_id(conversation_id)
            .role(role)
            .parts(Json(parts))
            .created_at(now_ms()),
    )
    .await?;
    Ok(())
}

pub async fn touch_conversation(db: &Db, id: &str) -> AppResult<()> {
    run(
        db,
        Conversation::filter_by_id(id).update().updated_at(now_ms()),
    )
    .await
}

pub async fn set_conversation_title(db: &Db, id: &str, title: String) -> AppResult<()> {
    let mut conversation = get_conversation(db, id).await?;
    conversation
        .update()
        .title(title)
        .updated_at(now_ms())
        .exec(&mut db.clone())
        .await?;
    Ok(())
}
