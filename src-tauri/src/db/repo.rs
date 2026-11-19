//! Small query helpers over the models.

use std::time::{SystemTime, UNIX_EPOCH};

use toasty::Db;

use super::models::{AppSetting, Conversation, Provider, StoredMessage};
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

/// Every conversation, pinned first, then most recently updated.
pub async fn all_conversations(db: &Db) -> AppResult<Vec<Conversation>> {
    let mut db = db.clone();
    let fields = Conversation::fields();
    Ok(Conversation::all()
        .order_by((fields.pinned().desc(), fields.updated_at().desc()))
        .exec(&mut db)
        .await?)
}

/// Conversations whose title or any message contains `needle`, in list order.
///
/// Matching runs in SQLite (`LIKE`, case-insensitive for ASCII) instead of
/// loading every message into memory.
pub async fn search_conversations(db: &Db, needle: &str) -> AppResult<Vec<Conversation>> {
    let pattern = like_contains(needle);
    let mut conn = db.clone();
    let message_fields = StoredMessage::fields();
    let hits: std::collections::HashSet<String> = StoredMessage::filter(
        message_fields
            .content()
            .like_with_escape(pattern.clone(), '\\'),
    )
    .select(StoredMessage::fields().conversation_id())
    .exec(&mut conn)
    .await?
    .into_iter()
    .collect();
    let fields = Conversation::fields();
    let titled = Conversation::filter(fields.title().like_with_escape(pattern, '\\'))
        .exec(&mut conn)
        .await?;
    let mut list = all_conversations(db).await?;
    list.retain(|c| hits.contains(&c.id) || titled.iter().any(|t| t.id == c.id));
    Ok(list)
}

/// `%needle%` with `LIKE` wildcards in `needle` matched literally.
fn like_contains(needle: &str) -> String {
    let mut pattern = String::with_capacity(needle.len() + 2);
    pattern.push('%');
    for c in needle.chars() {
        if matches!(c, '%' | '_' | '\\') {
            pattern.push('\\');
        }
        pattern.push(c);
    }
    pattern.push('%');
    pattern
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
    Ok(StoredMessage::filter_by_conversation_id(conversation_id)
        .order_by(StoredMessage::fields().created_at().asc())
        .exec(&mut db)
        .await?)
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
    let target = StoredMessage::filter_by_id(message_id)
        .first()
        .exec(&mut tx)
        .await?
        .filter(|m| m.conversation_id == conversation_id);

    if let Some(target) = target {
        let fields = StoredMessage::fields();
        StoredMessage::filter(
            fields
                .conversation_id()
                .eq(conversation_id)
                .and(fields.created_at().ge(target.created_at)),
        )
        .delete()
        .exec(&mut tx)
        .await?;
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

const DEFAULT_PROVIDER_KEY: &str = "default_provider_id";
const DEFAULT_MODEL_KEY: &str = "default_model";

/// Providers, oldest first.
pub async fn all_providers(db: &Db) -> AppResult<Vec<Provider>> {
    let mut db = db.clone();
    Ok(Provider::all()
        .order_by(Provider::fields().created_at().asc())
        .exec(&mut db)
        .await?)
}

pub async fn get_provider(db: &Db, id: &str) -> AppResult<Provider> {
    let mut db = db.clone();
    Provider::filter_by_id(id)
        .first()
        .exec(&mut db)
        .await?
        .ok_or_else(|| AppError::NotFound("provider".into()))
}

/// Deletes a provider and clears the default model if it pointed there.
pub async fn delete_provider(db: &Db, id: &str) -> AppResult<()> {
    let mut db = db.clone();
    let mut tx = db.transaction().await?;
    Provider::filter_by_id(id).delete().exec(&mut tx).await?;
    if setting(&mut tx, DEFAULT_PROVIDER_KEY).await?.as_deref() == Some(id) {
        for key in [DEFAULT_PROVIDER_KEY, DEFAULT_MODEL_KEY] {
            AppSetting::filter_by_key(key)
                .delete()
                .exec(&mut tx)
                .await?;
        }
    }
    tx.commit().await?;
    Ok(())
}

/// `(provider_id, model)` of the last picked model, if any.
pub async fn default_model(db: &Db) -> AppResult<Option<(String, String)>> {
    let mut db = db.clone();
    let provider = setting(&mut db, DEFAULT_PROVIDER_KEY).await?;
    let model = setting(&mut db, DEFAULT_MODEL_KEY).await?;
    Ok(provider.zip(model))
}

/// Remembers the model on the conversation and as the default for new chats.
pub async fn set_conversation_model(
    db: &Db,
    conversation_id: &str,
    provider_id: &str,
    model: &str,
) -> AppResult<()> {
    let mut db = db.clone();
    let mut tx = db.transaction().await?;
    Conversation::filter_by_id(conversation_id)
        .update()
        .model_provider_id(Some(provider_id.to_owned()))
        .model(Some(model.to_owned()))
        .exec(&mut tx)
        .await?;
    put_default_model(&mut tx, provider_id, model).await?;
    tx.commit().await?;
    Ok(())
}

/// Sets the model new chats start with, without touching any conversation.
pub async fn set_default_model(db: &Db, provider_id: &str, model: &str) -> AppResult<()> {
    let mut db = db.clone();
    let mut tx = db.transaction().await?;
    put_default_model(&mut tx, provider_id, model).await?;
    tx.commit().await?;
    Ok(())
}

async fn put_default_model(
    exec: &mut dyn toasty::Executor,
    provider_id: &str,
    model: &str,
) -> AppResult<()> {
    for (key, value) in [
        (DEFAULT_PROVIDER_KEY, provider_id),
        (DEFAULT_MODEL_KEY, model),
    ] {
        AppSetting::filter_by_key(key).delete().exec(exec).await?;
        AppSetting::create()
            .key(key)
            .value(value)
            .exec(exec)
            .await?;
    }
    Ok(())
}

/// Deletes untouched chats that never got a message. New chats are now drafts
/// until their first message, so these are leftovers from older versions.
pub async fn prune_empty_conversations(db: &Db) -> AppResult<usize> {
    let mut conn = db.clone();
    let fields = Conversation::fields();
    let candidates = Conversation::filter(fields.title().eq(DEFAULT_TITLE))
        .exec(&mut conn)
        .await?;
    let mut pruned = 0;
    for conv in candidates.iter().filter(|c| c.created_at == c.updated_at) {
        let has_messages = StoredMessage::filter_by_conversation_id(&conv.id)
            .first()
            .exec(&mut conn)
            .await?
            .is_some();
        if !has_messages {
            delete_conversation(db, &conv.id).await?;
            pruned += 1;
        }
    }
    Ok(pruned)
}

async fn setting(exec: &mut dyn toasty::Executor, key: &str) -> AppResult<Option<String>> {
    Ok(AppSetting::filter_by_key(key)
        .first()
        .exec(exec)
        .await?
        .map(|s| s.value))
}

/// Sets `updated_at` to now.
pub async fn touch_conversation(db: &Db, id: &str) -> AppResult<()> {
    let mut db = db.clone();
    Conversation::filter_by_id(id)
        .update()
        .updated_at(now_ms())
        .exec(&mut db)
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn test_db() -> Db {
        crate::db::open_url("sqlite::memory:").await.unwrap()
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
    async fn prunes_only_untouched_empty_chats() {
        let db = test_db().await;
        let empty = create_conversation(&db).await.unwrap();
        let used = create_conversation(&db).await.unwrap();
        insert_message(&db, "m1", &used.id, 1).await;
        insert_conversation(&db, "titled").await;

        assert_eq!(prune_empty_conversations(&db).await.unwrap(), 1);
        let mut ids: Vec<_> = all_conversations(&db)
            .await
            .unwrap()
            .into_iter()
            .map(|c| c.id)
            .collect();
        ids.sort();
        let mut expected = vec![used.id, "titled".to_string()];
        expected.sort();
        assert_eq!(ids, expected);
        assert!(get_conversation(&db, &empty.id).await.is_err());
    }

    #[tokio::test]
    async fn messages_come_back_oldest_first() {
        let db = test_db().await;
        insert_conversation(&db, "c1").await;
        insert_message(&db, "late", "c1", 3).await;
        insert_message(&db, "early", "c1", 1).await;
        insert_message(&db, "middle", "c1", 2).await;

        assert_eq!(message_ids(&db, "c1").await, ["early", "middle", "late"]);
    }

    #[tokio::test]
    async fn conversations_list_pinned_then_recent() {
        let db = test_db().await;
        let mut conn = db.clone();
        for (id, pinned, updated_at) in [("old", false, 1), ("pin", true, 0), ("new", false, 5)] {
            Conversation::create()
                .id(id)
                .title(id)
                .pinned(pinned)
                .created_at(0)
                .updated_at(updated_at)
                .exec(&mut conn)
                .await
                .unwrap();
        }

        let ids: Vec<_> = all_conversations(&db)
            .await
            .unwrap()
            .into_iter()
            .map(|c| c.id)
            .collect();
        assert_eq!(ids, ["pin", "new", "old"]);
    }

    #[tokio::test]
    async fn search_matches_titles_and_messages_case_insensitively() {
        let db = test_db().await;
        insert_conversation(&db, "c1").await;
        insert_conversation(&db, "c2").await;
        insert_conversation(&db, "c3").await;
        insert_message(&db, "Rust Borrow", "c2", 1).await;
        insert_message(&db, "100% sure", "c3", 1).await;

        let ids = |list: Vec<Conversation>| list.into_iter().map(|c| c.id).collect::<Vec<_>>();
        let mut by_title = ids(search_conversations(&db, "TEST").await.unwrap());
        by_title.sort();
        assert_eq!(by_title, ["c1", "c2", "c3"]);
        assert_eq!(
            ids(search_conversations(&db, "borrow").await.unwrap()),
            ["c2"]
        );
        // `%` is matched literally rather than as a wildcard.
        assert_eq!(
            ids(search_conversations(&db, "0% s").await.unwrap()),
            ["c3"]
        );
        assert!(search_conversations(&db, "_orrow")
            .await
            .unwrap()
            .is_empty());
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
