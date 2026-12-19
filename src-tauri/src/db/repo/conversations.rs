use super::{like_contains, new_id, now_ms, required, run};
use crate::db::models::{
    AppSetting, Conversation, Message, MessagePart, MessageRole, ReplyVariant,
};
use crate::error::{AppError, AppResult};
use std::collections::HashSet;
use toasty::{schema::Load, stmt::Type, Db, Json};

mod history;
pub(crate) use history::{has_history, history_page, replacement_sequence};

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

/// SQLite LIKE only folds ASCII. Even ASCII queries containing i or k can
/// match Unicode lowercasing of İ (i + combining dot) or K. LIKE also stops
/// at NUL and has a 50,000-byte pattern limit, including escapes.
pub(super) fn search_pattern(needle: &str) -> Option<String> {
    if !needle.is_ascii() || needle.contains(['i', 'I', 'k', 'K', '\0']) {
        return None;
    }
    let pattern = like_contains(needle);
    (pattern.len() <= 50_000).then_some(pattern)
}

/// Match titles and visible text parts (not reasoning, tool data or JSON keys).
pub async fn search_conversations(db: &Db, needle: &str) -> AppResult<Vec<Conversation>> {
    let (predicate, parameter) = if let Some(pattern) = search_pattern(needle) {
        (
            r"c.title LIKE ?1 ESCAPE '\' OR EXISTS (
                SELECT 1 FROM messages m, json_each(m.parts) part
                WHERE m.conversation_id = c.id AND part.value ->> '$.type' = 'text'
                AND part.value ->> '$.text' LIKE ?1 ESCAPE '\')",
            pattern,
        )
    } else {
        let ids = matching_chat_ids(db, &needle.to_lowercase()).await?;
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        // A single bound array avoids SQLite's parameter limit and keeps the
        // same pinned/recency ordering as the LIKE query, including ties.
        (
            "c.id IN (SELECT value FROM json_each(?1))",
            serde_json::to_string(&ids).map_err(|e| AppError::Database(e.to_string()))?,
        )
    };
    let rows = toasty::sql::query(format!(
        "SELECT c.id, c.title, c.pinned, c.created_at, c.updated_at,
                c.model_provider_id, c.model FROM conversations c
            WHERE {predicate} ORDER BY c.pinned DESC, c.updated_at DESC, c.rowid"
    ))
    .bind(parameter)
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

async fn matching_chat_ids(db: &Db, folded: &str) -> AppResult<HashSet<String>> {
    const PAGE: usize = 128;
    let mut ids = HashSet::new();
    let mut db = db.clone();
    let mut after = 0_i64;
    loop {
        let rows = toasty::sql::query(
            "SELECT rowid, id, title FROM conversations WHERE rowid > ?1 ORDER BY rowid LIMIT ?2",
        )
        .bind(after)
        .bind(PAGE as i64)
        .exec(&mut db)
        .await?;
        let count = rows.len();
        for row in rows {
            let (cursor, id, title) = <(i64, String, String)>::load(row)?;
            after = cursor;
            if title.to_lowercase().contains(folded) {
                ids.insert(id);
            }
        }
        if count < PAGE {
            break;
        }
    }

    // A page can end in the middle of a message. Seek by message rowid
    // and array index, keeping adjacent text parts separate.
    let (mut message, mut part) = (0_i64, -1_i64);
    loop {
        let rows = toasty::sql::query(
            "SELECT m.rowid, p.key, m.conversation_id, p.value ->> '$.text'
             FROM messages m CROSS JOIN json_each(m.parts) p
             WHERE m.rowid >= ?1 AND (m.rowid, p.key) > (?1, ?2)
               AND p.value ->> '$.type' = 'text'
             ORDER BY m.rowid, p.key LIMIT ?3",
        )
        .bind(message)
        .bind(part)
        .bind(PAGE as i64)
        .column_types([Type::I64, Type::I64, Type::String, Type::String])
        .exec(&mut db)
        .await?;
        let count = rows.len();
        for row in rows {
            let (cursor, key, id, text) = <(i64, i64, String, String)>::load(row)?;
            (message, part) = (cursor, key);
            if !ids.contains(&id) && text.to_lowercase().contains(folded) {
                ids.insert(id);
            }
        }
        if count < PAGE {
            return Ok(ids);
        }
    }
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

fn project_key(id: &str) -> String {
    format!("project:{id}")
}

pub(crate) async fn saved_project(db: &Db, id: &str) -> AppResult<Option<String>> {
    super::setting(&mut db.clone(), &project_key(id)).await
}

pub(crate) async fn save_project(db: &Db, id: &str, bookmark: &str) -> AppResult<()> {
    super::transaction(db, async move |tx| {
        // A native picker may return after the conversation was deleted.
        if Conversation::filter_by_id(id)
            .first()
            .exec(tx)
            .await?
            .is_none()
        {
            return Err(AppError::NotFound("conversation".into()));
        }
        super::put_setting(tx, &project_key(id), bookmark).await
    })
    .await
}

pub(crate) async fn forget_saved_project(db: &Db, id: &str) -> AppResult<()> {
    AppSetting::filter_by_key(project_key(id))
        .delete()
        .exec(&mut db.clone())
        .await?;
    Ok(())
}

/// Deletes the conversation, messages, reply variants and folder choice atomically.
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
        AppSetting::filter_by_key(project_key(id))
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

// The owner registry allows one running turn per conversation. Append to the
// active answer without replacing it, or start an assistant row if this turn
// has none yet. A deleted conversation has no last message to attach to.
pub(crate) async fn record_project_change(
    db: &Db,
    chat: &str,
    receipt: MessagePart,
) -> AppResult<()> {
    super::transaction(db, async move |tx| {
        let last = Message::filter_by_conversation_id(chat)
            .order_by(Message::fields().sequence().desc())
            .first()
            .exec(tx)
            .await?
            .ok_or_else(|| AppError::NotFound("conversation".into()))?;
        if last.role == MessageRole::Assistant {
            let mut parts = last.parts;
            parts.0.push(receipt);
            Message::filter_by_id(last.id)
                .update()
                .parts(parts)
                .exec(tx)
                .await?;
        } else {
            Message::create()
                .id(new_id())
                .conversation_id(chat)
                .role(MessageRole::Assistant)
                .parts(Json(vec![receipt]))
                .sequence(Some(last.sequence.unwrap_or(0) + 1))
                .created_at(now_ms())
                .exec(tx)
                .await?;
        }
        Ok(())
    })
    .await
}

// Remove only this run's provisional receipts in the same transaction that
// commits their in-order counterparts. A rollback leaves the approvals visible.
pub(crate) async fn commit_reviewed_reply(
    db: &Db,
    chat: &str,
    user: &str,
    text: String,
    reply: String,
    parts: Vec<MessagePart>,
    revisions: Vec<String>,
) -> AppResult<()> {
    super::transaction(db, async move |tx| {
        replace_in(tx, chat, user, text, reply, parts, &revisions).await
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
    commit_reviewed_reply(
        db,
        conversation_id,
        user_id,
        text,
        reply_id,
        parts,
        Vec::new(),
    )
    .await
}

async fn replace_in(
    tx: &mut toasty::Transaction<'_>,
    conversation_id: &str,
    user_id: &str,
    text: String,
    reply_id: String,
    parts: Vec<MessagePart>,
    revisions: &[String],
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
    for mut message in later {
        if message.role != MessageRole::Assistant {
            return Err(AppError::Invalid(
                "Conversation changed. Reopen it and try again.".into(),
            ));
        }
        if !revisions.is_empty() {
            message
                .parts
                .0
                .retain(|p| !matches!(p, MessagePart::Tool { id, .. } if revisions.contains(id)));
            if message.parts.0.is_empty() {
                // This turn started with no prior answer. Don't create a
                // spurious empty reply version from the approval-only row.
                Message::filter_by_id(&message.id).delete().exec(tx).await?;
                continue;
            }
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

pub async fn reply_variants(db: &Db, chat: &str, user: &str) -> AppResult<Vec<(String, i64)>> {
    let f = ReplyVariant::fields();
    run(
        db,
        ReplyVariant::filter(f.conversation_id().eq(chat).and(f.user_id().eq(user)))
            .order_by((f.created_at().desc(), f.id().desc()))
            .select((f.id(), f.created_at())),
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
            &[],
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
