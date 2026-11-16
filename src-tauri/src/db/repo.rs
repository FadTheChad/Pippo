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

/// Deletes a conversation and all of its messages atomically.
pub async fn delete_conversation(db: &Db, id: &str) -> AppResult<()> {
    let mut db = db.clone();
    let mut tx = db.transaction().await?;
    StoredMessage::filter_by_conversation_id(id)
        .delete()
        .exec(&mut tx)
        .await?;
    Conversation::filter_by_id(id)
        .delete()
        .exec(&mut tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

/// Deletes `message_id` and every later message in the conversation atomically.
/// A message ID that does not belong to the conversation is a no-op.
pub async fn delete_messages_from(
    db: &Db,
    conversation_id: &str,
    message_id: &str,
) -> AppResult<()> {
    let mut db = db.clone();
    let mut tx = db.transaction().await?;
    let mut msgs = StoredMessage::filter_by_conversation_id(conversation_id)
        .exec(&mut tx)
        .await?;
    msgs.sort_by_key(|m| m.created_at);

    if let Some(pos) = msgs.iter().position(|m| m.id == message_id) {
        for message in &msgs[pos..] {
            StoredMessage::filter_by_id(&message.id)
                .delete()
                .exec(&mut tx)
                .await?;
        }
    }

    tx.commit().await?;
    Ok(())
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

#[cfg(test)]
mod tests {
    use super::*;

    async fn test_db() -> Db {
        let db = Db::builder()
            .models(toasty::models!(Conversation, StoredMessage))
            .connect("sqlite::memory:")
            .await
            .unwrap();
        db.push_schema().await.unwrap();
        db
    }

    async fn insert_conversation(db: &Db, id: &str) {
        let mut db = db.clone();
        Conversation::create()
            .id(id)
            .title("Test chat")
            .pinned(false)
            .created_at(0)
            .updated_at(0)
            .exec(&mut db)
            .await
            .unwrap();
    }

    async fn insert_message(db: &Db, id: &str, conversation_id: &str, created_at: i64) {
        let mut db = db.clone();
        StoredMessage::create()
            .id(id)
            .conversation_id(conversation_id)
            .role("user")
            .content(id)
            .reasoning(None)
            .tool_calls(None)
            .created_at(created_at)
            .exec(&mut db)
            .await
            .unwrap();
    }

    async fn message_ids(db: &Db, conversation_id: &str) -> Vec<String> {
        messages(db, conversation_id)
            .await
            .unwrap()
            .into_iter()
            .map(|message| message.id)
            .collect()
    }

    async fn conversation(db: &Db, id: &str) -> Option<Conversation> {
        let mut db = db.clone();
        Conversation::filter_by_id(id)
            .first()
            .exec(&mut db)
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn delete_conversation_deletes_only_the_conversation_and_its_messages() {
        let db = test_db().await;
        insert_conversation(&db, "c1").await;
        insert_conversation(&db, "c2").await;
        insert_message(&db, "m1", "c1", 1).await;
        insert_message(&db, "m2", "c1", 2).await;
        insert_message(&db, "other", "c2", 1).await;

        delete_conversation(&db, "c1").await.unwrap();

        assert!(conversation(&db, "c1").await.is_none());
        assert!(conversation(&db, "c2").await.is_some());
        assert!(message_ids(&db, "c1").await.is_empty());
        assert_eq!(message_ids(&db, "c2").await, ["other"]);
    }

    #[tokio::test]
    async fn delete_conversation_rolls_back_messages_when_conversation_delete_fails() {
        let db = test_db().await;
        insert_conversation(&db, "c1").await;
        insert_message(&db, "m1", "c1", 1).await;
        let mut raw_db = db.clone();
        toasty::sql::statement(
            "CREATE TRIGGER fail_conversation_delete \
             BEFORE DELETE ON conversations WHEN OLD.id = 'c1' \
             BEGIN SELECT RAISE(ABORT, 'forced failure'); END",
        )
        .exec(&mut raw_db)
        .await
        .unwrap();

        assert!(delete_conversation(&db, "c1").await.is_err());

        assert!(conversation(&db, "c1").await.is_some());
        assert_eq!(message_ids(&db, "c1").await, ["m1"]);
    }

    #[tokio::test]
    async fn delete_messages_from_deletes_the_selected_and_later_messages() {
        let db = test_db().await;
        insert_conversation(&db, "c1").await;
        insert_conversation(&db, "c2").await;
        insert_message(&db, "m1", "c1", 1).await;
        insert_message(&db, "m2", "c1", 2).await;
        insert_message(&db, "m3", "c1", 3).await;
        insert_message(&db, "other", "c2", 4).await;

        delete_messages_from(&db, "c1", "m2").await.unwrap();

        assert_eq!(message_ids(&db, "c1").await, ["m1"]);
        assert_eq!(message_ids(&db, "c2").await, ["other"]);
    }

    #[tokio::test]
    async fn delete_messages_from_rolls_back_earlier_deletes_on_failure() {
        let db = test_db().await;
        insert_conversation(&db, "c1").await;
        insert_message(&db, "m1", "c1", 1).await;
        insert_message(&db, "m2", "c1", 2).await;
        insert_message(&db, "m3", "c1", 3).await;
        let mut raw_db = db.clone();
        toasty::sql::statement(
            "CREATE TRIGGER fail_message_delete \
             BEFORE DELETE ON stored_messages WHEN OLD.id = 'm3' \
             BEGIN SELECT RAISE(ABORT, 'forced failure'); END",
        )
        .exec(&mut raw_db)
        .await
        .unwrap();

        assert!(delete_messages_from(&db, "c1", "m2").await.is_err());

        assert_eq!(message_ids(&db, "c1").await, ["m1", "m2", "m3"]);
    }

    #[tokio::test]
    async fn delete_messages_from_missing_or_foreign_id_is_a_no_op() {
        let db = test_db().await;
        insert_conversation(&db, "c1").await;
        insert_conversation(&db, "c2").await;
        insert_message(&db, "m1", "c1", 1).await;
        insert_message(&db, "m2", "c1", 2).await;
        insert_message(&db, "other", "c2", 1).await;

        delete_messages_from(&db, "c1", "missing").await.unwrap();
        delete_messages_from(&db, "c1", "other").await.unwrap();

        assert_eq!(message_ids(&db, "c1").await, ["m1", "m2"]);
        assert_eq!(message_ids(&db, "c2").await, ["other"]);
    }
}
