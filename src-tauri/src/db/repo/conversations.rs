use super::{like_contains, new_id, now_ms, required, run};
use crate::db::models::{Conversation, Message, MessagePart, MessageRole, ReplyVariant};
use crate::error::{AppError, AppResult};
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
    // SQLite LIKE only folds ASCII. Fall back to Unicode matching on visible text.
    if !needle.is_ascii() || needle.to_ascii_lowercase().contains(['i', 'k']) {
        let folded = needle.to_lowercase();
        let mut matches = Vec::new();
        for chat in list_conversations(db).await? {
            if chat.title.to_lowercase().contains(&folded) || list_messages(db,&chat.id).await?.iter().any(|m|m.parts.iter().any(|p|matches!(p,MessagePart::Text{text} if text.to_lowercase().contains(&folded)))) {matches.push(chat);}
        }
        return Ok(matches);
    }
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
            .order_by(Message::fields().sequence().asc()),
    )
    .await
}

/// Deletes a conversation and all of its messages atomically.
pub async fn delete_conversation(db: &Db, id: &str) -> AppResult<()> {
    super::transaction(db, async move |tx| {
        ReplyVariant::filter_by_conversation_id(id)
            .delete()
            .exec(tx)
            .await?;
        Message::filter_by_conversation_id(id)
            .delete()
            .exec(tx)
            .await?;
        Conversation::filter_by_id(id).delete().exec(tx).await?;
        Ok(())
    })
    .await
}

pub async fn set_pinned(db: &Db, id: &str, pinned: bool) -> AppResult<()> {
    get_conversation(db, id)
        .await?
        .update()
        .pinned(pinned)
        .exec(&mut db.clone())
        .await?;
    Ok(())
}

pub async fn add_message(
    db: &Db,
    id: String,
    conversation_id: &str,
    role: MessageRole,
    parts: Vec<MessagePart>,
) -> AppResult<()> {
    super::transaction(db, async move |tx| {
        if Conversation::filter_by_id(conversation_id)
            .first()
            .exec(tx)
            .await?
            .is_none()
        {
            return Err(AppError::NotFound("conversation".into()));
        }
        let last = Message::filter_by_conversation_id(conversation_id)
            .order_by(Message::fields().sequence().desc())
            .first()
            .exec(tx)
            .await?;
        Message::create()
            .id(id)
            .conversation_id(conversation_id)
            .role(role)
            .parts(Json(parts))
            .sequence(Some(last.and_then(|m| m.sequence).unwrap_or(0) + 1))
            .created_at(now_ms())
            .exec(tx)
            .await?;
        Ok(())
    })
    .await
}

/// Replace only the exchange that was actually streamed against. Never hold a DB lock across inference.
pub async fn replace_exchange(
    db: &Db,
    conversation_id: &str,
    user_id: &str,
    text: String,
    reply_id: String,
    parts: Vec<MessagePart>,
) -> AppResult<()> {
    super::transaction(db, async move |tx| {
        replace_in(tx, conversation_id, user_id, text, reply_id, parts).await
    })
    .await
}

async fn replace_in(
    tx: &mut toasty::Transaction<'_>,
    conversation_id: &str,
    user_id: &str,
    text: String,
    reply_id: String,
    parts: Vec<MessagePart>,
) -> AppResult<()> {
    let mut user = Message::filter_by_id(user_id)
        .first()
        .exec(tx)
        .await?
        .filter(|m| m.conversation_id == conversation_id && m.role == MessageRole::User)
        .ok_or_else(|| AppError::NotFound("message".into()))?;
    let sequence = user
        .sequence
        .ok_or_else(|| AppError::Database("Missing message sequence".into()))?;
    let f = Message::fields();
    let later = Message::filter(
        f.conversation_id()
            .eq(conversation_id)
            .and(f.sequence().gt(Some(sequence))),
    )
    .exec(tx)
    .await?;
    for message in later {
        if message.role != MessageRole::Assistant {
            return Err(AppError::Invalid(
                "Conversation changed. Reopen it and try again.".into(),
            ));
        }
        let original = user
            .parts
            .iter()
            .filter_map(|p| match p {
                MessagePart::Text { text } => Some(text.as_str()),
                _ => None,
            })
            .collect::<String>();
        ReplyVariant::create()
            .id(&message.id)
            .conversation_id(conversation_id)
            .user_id(user_id)
            .user_text(original)
            .parts(message.parts)
            .created_at(message.created_at)
            .exec(tx)
            .await?;
        Message::filter_by_id(&message.id).delete().exec(tx).await?;
    }
    user.update()
        .parts(Json(vec![MessagePart::Text { text }]))
        .exec(tx)
        .await?;
    Message::create()
        .id(reply_id)
        .conversation_id(conversation_id)
        .role(MessageRole::Assistant)
        .sequence(Some(sequence + 1))
        .parts(Json(parts))
        .created_at(now_ms())
        .exec(tx)
        .await?;
    Ok(())
}

pub async fn reply_variants(db: &Db, chat: &str, user: &str) -> AppResult<Vec<String>> {
    let f = ReplyVariant::fields();
    run(
        db,
        ReplyVariant::filter(f.conversation_id().eq(chat).and(f.user_id().eq(user)))
            .order_by((f.created_at().desc(), f.id().desc()))
            .select(f.id()),
    )
    .await
}
pub async fn restore_variant(db: &Db, chat: &str, user: &str, id: &str) -> AppResult<()> {
    super::transaction(db, async move |tx| {
        let variant = ReplyVariant::filter_by_id(id)
            .first()
            .exec(tx)
            .await?
            .filter(|v| v.conversation_id == chat && v.user_id == user)
            .ok_or_else(|| AppError::NotFound("reply version".into()))?;
        ReplyVariant::filter_by_id(id).delete().exec(tx).await?;
        replace_in(
            tx,
            chat,
            user,
            variant.user_text,
            variant.id,
            variant.parts.0,
        )
        .await
    })
    .await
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
