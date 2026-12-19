//! Keyset reads for the provider's context window, independent of the UI transcript.

use toasty::{Db, Json};

use crate::db::models::{Message, MessagePart, MessageRole};
use crate::db::repo::run;
use crate::error::{AppError, AppResult};

/// Resolve a retry without decoding the skipped exchange or scanning older bodies.
/// A rejected initial send can have a client-side ID but no persisted row.
pub(crate) async fn replacement_sequence(
    db: &Db,
    conversation_id: &str,
    user_id: &str,
) -> AppResult<Option<i64>> {
    let f = Message::fields();
    let latest = run(
        db,
        Message::filter(
            f.conversation_id()
                .eq(conversation_id)
                .and(f.role().eq(MessageRole::User)),
        )
        .order_by(f.sequence().desc())
        .select((f.id(), f.sequence()))
        .first(),
    )
    .await?;
    if let Some((_, sequence)) = latest.filter(|(id, _)| id == user_id) {
        return sequence
            .map(Some)
            .ok_or_else(|| AppError::Database("Missing message sequence".into()));
    }
    let existing = Message::filter(
        f.conversation_id()
            .eq(conversation_id)
            .and(f.id().eq(user_id)),
    );
    if run(db, existing.count()).await? != 0 {
        return Err(AppError::Invalid(
            "Only the latest exchange can be replaced.".into(),
        ));
    }
    Ok(None)
}

pub(crate) type HistoryRow = (Option<i64>, MessageRole, Json<Vec<MessagePart>>);

fn history_filter(conversation_id: &str, before: Option<i64>) -> toasty::stmt::Expr<bool> {
    let f = Message::fields();
    let chat = f.conversation_id().eq(conversation_id);
    match before {
        Some(sequence) => chat.and(f.sequence().lt(Some(sequence))),
        None => chat,
    }
}

/// Even when the prompt leaves no room for history, auto-titling needs to know
/// whether this is the first message. Check for one row without fetching parts.
pub(crate) async fn has_history(
    db: &Db,
    conversation_id: &str,
    before: Option<i64>,
) -> AppResult<bool> {
    let query = Message::filter(history_filter(conversation_id, before))
        .select(Message::fields().id())
        .first();
    Ok(run(db, query).await?.is_some())
}

pub(crate) async fn history_page(
    db: &Db,
    conversation_id: &str,
    before: Option<i64>,
    limit: usize,
) -> AppResult<Vec<HistoryRow>> {
    let f = Message::fields();
    run(
        db,
        Message::filter(history_filter(conversation_id, before))
            .order_by(f.sequence().desc())
            .limit(limit)
            .select((f.sequence(), f.role(), f.parts())),
    )
    .await
}
