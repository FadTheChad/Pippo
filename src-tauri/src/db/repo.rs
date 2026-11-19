//! Small query helpers over the models.

use std::time::{SystemTime, UNIX_EPOCH};

use toasty::Db;

use super::models::{AppSetting, Book, BookSection, Conversation, Note, Provider, StoredMessage};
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

/// Every imported book, most recently opened first.
pub async fn all_books(db: &Db) -> AppResult<Vec<Book>> {
    let mut db = db.clone();
    Ok(Book::all()
        .order_by(Book::fields().updated_at().desc())
        .exec(&mut db)
        .await?)
}

pub async fn get_book(db: &Db, id: &str) -> AppResult<Book> {
    let mut db = db.clone();
    Book::filter_by_id(id)
        .first()
        .exec(&mut db)
        .await?
        .ok_or_else(|| AppError::NotFound("book".into()))
}

/// Sections in global reading order, including their text.
pub async fn book_sections(db: &Db, book_id: &str) -> AppResult<Vec<BookSection>> {
    let mut db = db.clone();
    Ok(BookSection::filter_by_book_id(book_id)
        .order_by(BookSection::fields().position().asc())
        .exec(&mut db)
        .await?)
}

pub async fn get_section(db: &Db, section_id: &str) -> AppResult<BookSection> {
    let mut db = db.clone();
    BookSection::filter_by_id(section_id)
        .first()
        .exec(&mut db)
        .await?
        .ok_or_else(|| AppError::NotFound("section".into()))
}

/// Inserts a book and all its sections atomically.
pub async fn insert_book(db: &Db, book: Book, sections: Vec<BookSection>) -> AppResult<()> {
    let mut db = db.clone();
    let mut tx = db.transaction().await?;
    Book::create()
        .id(book.id)
        .title(book.title)
        .author(book.author)
        .file_name(book.file_name)
        .page_count(book.page_count)
        .created_at(book.created_at)
        .updated_at(book.updated_at)
        .exec(&mut tx)
        .await?;
    for section in sections {
        BookSection::create()
            .id(section.id)
            .book_id(section.book_id)
            .parent_id(section.parent_id)
            .position(section.position)
            .depth(section.depth)
            .title(section.title)
            .start_page(section.start_page)
            .end_page(section.end_page)
            .text(section.text)
            .char_count(section.char_count)
            .exec(&mut tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}

pub async fn rename_book(db: &Db, id: &str, title: String) -> AppResult<()> {
    let mut book = get_book(db, id).await?;
    let mut db = db.clone();
    book.update()
        .title(title)
        .updated_at(now_ms())
        .exec(&mut db)
        .await?;
    Ok(())
}

pub async fn touch_book(db: &Db, id: &str) -> AppResult<()> {
    let mut book = get_book(db, id).await?;
    let mut db = db.clone();
    book.update().updated_at(now_ms()).exec(&mut db).await?;
    Ok(())
}

/// Deletes a book, its sections and its notes atomically.
pub async fn delete_book(db: &Db, id: &str) -> AppResult<()> {
    get_book(db, id).await?;
    let mut db = db.clone();
    let mut tx = db.transaction().await?;
    Note::filter_by_book_id(id).delete().exec(&mut tx).await?;
    BookSection::filter_by_book_id(id)
        .delete()
        .exec(&mut tx)
        .await?;
    Book::filter_by_id(id).delete().exec(&mut tx).await?;
    tx.commit().await?;
    Ok(())
}

/// `(section_count, note_count)` for one book.
pub async fn book_counts(db: &Db, book_id: &str) -> AppResult<(i64, i64)> {
    let mut conn = db.clone();
    let sections = BookSection::filter_by_book_id(book_id)
        .exec(&mut conn)
        .await?
        .len() as i64;
    let notes = Note::filter_by_book_id(book_id)
        .exec(&mut conn)
        .await?
        .len() as i64;
    Ok((sections, notes))
}

pub async fn insert_note(db: &Db, note: Note) -> AppResult<()> {
    let mut db = db.clone();
    Note::create()
        .id(note.id)
        .book_id(note.book_id)
        .title(note.title)
        .content(note.content)
        .section_ids(note.section_ids)
        .status(note.status)
        .model_provider_id(note.model_provider_id)
        .model(note.model)
        .created_at(note.created_at)
        .updated_at(note.updated_at)
        .exec(&mut db)
        .await?;
    Ok(())
}

pub async fn get_note(db: &Db, id: &str) -> AppResult<Note> {
    let mut db = db.clone();
    Note::filter_by_id(id)
        .first()
        .exec(&mut db)
        .await?
        .ok_or_else(|| AppError::NotFound("note".into()))
}

pub async fn notes_for_book(db: &Db, book_id: &str) -> AppResult<Vec<Note>> {
    let mut db = db.clone();
    Ok(Note::filter_by_book_id(book_id)
        .order_by(Note::fields().updated_at().desc())
        .exec(&mut db)
        .await?)
}

pub async fn update_note_content(
    db: &Db,
    id: &str,
    content: String,
    status: &str,
) -> AppResult<()> {
    let mut note = get_note(db, id).await?;
    let mut db = db.clone();
    note.update()
        .content(content)
        .status(status)
        .updated_at(now_ms())
        .exec(&mut db)
        .await?;
    Ok(())
}

pub async fn save_note(db: &Db, id: &str, title: String, content: String) -> AppResult<()> {
    let mut note = get_note(db, id).await?;
    let mut db = db.clone();
    note.update()
        .title(title)
        .content(content)
        .updated_at(now_ms())
        .exec(&mut db)
        .await?;
    Ok(())
}

pub async fn delete_note(db: &Db, id: &str) -> AppResult<()> {
    get_note(db, id).await?;
    let mut db = db.clone();
    Note::filter_by_id(id).delete().exec(&mut db).await?;
    Ok(())
}

/// Marks work left by a previous process as interrupted. Returns the count.
pub async fn fail_interrupted_notes(db: &Db) -> AppResult<usize> {
    let mut db = db.clone();
    let interrupted = Note::filter(Note::fields().status().eq("generating"))
        .exec(&mut db)
        .await?
        .len();
    Note::filter(Note::fields().status().eq("generating"))
        .update()
        .status("failed")
        .updated_at(now_ms())
        .exec(&mut db)
        .await?;
    Ok(interrupted)
}

/// Case-insensitive substring matches in section text, capped at `limit`.
pub async fn search_sections(
    db: &Db,
    query: &str,
    book_id: Option<&str>,
    limit: usize,
) -> AppResult<Vec<BookSection>> {
    let pattern = like_contains(query);
    let mut conn = db.clone();
    let fields = BookSection::fields();
    let mut matches = if let Some(book_id) = book_id {
        BookSection::filter(
            fields
                .text()
                .like_with_escape(pattern.clone(), '\\')
                .and(fields.book_id().eq(book_id)),
        )
        .order_by(fields.position().asc())
        .exec(&mut conn)
        .await?
    } else {
        BookSection::filter(fields.text().like_with_escape(pattern, '\\'))
            .order_by(fields.position().asc())
            .exec(&mut conn)
            .await?
    };
    matches.truncate(limit);
    Ok(matches)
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

    fn book(id: &str) -> Book {
        Book {
            id: id.into(),
            title: format!("Book {id}"),
            author: None,
            file_name: format!("{id}.pdf"),
            page_count: 3,
            created_at: 1,
            updated_at: 1,
        }
    }

    fn section(id: &str, book_id: &str, parent_id: Option<&str>, position: i64) -> BookSection {
        BookSection {
            id: id.into(),
            book_id: book_id.into(),
            parent_id: parent_id.map(Into::into),
            position,
            depth: i64::from(parent_id.is_some()),
            title: format!("Section {id}"),
            start_page: position + 1,
            end_page: position + 1,
            text: format!("Text {id}"),
            char_count: 6,
        }
    }

    fn note(id: &str, book_id: &str, status: &str) -> Note {
        Note {
            id: id.into(),
            book_id: book_id.into(),
            title: format!("Note {id}"),
            content: String::new(),
            section_ids: "[]".into(),
            status: status.into(),
            model_provider_id: None,
            model: None,
            created_at: 1,
            updated_at: 1,
        }
    }

    #[tokio::test]
    async fn inserts_books_with_sections_and_deletes_all_owned_rows() {
        let db = test_db().await;
        insert_book(
            &db,
            book("b1"),
            vec![
                section("s1", "b1", None, 1),
                section("s2", "b1", Some("s1"), 0),
            ],
        )
        .await
        .unwrap();
        insert_book(&db, book("b2"), vec![section("other", "b2", None, 0)])
            .await
            .unwrap();
        insert_note(&db, note("n1", "b1", "done")).await.unwrap();
        insert_note(&db, note("other-note", "b2", "done"))
            .await
            .unwrap();

        assert_eq!(book_counts(&db, "b1").await.unwrap(), (2, 1));
        let sections = book_sections(&db, "b1").await.unwrap();
        assert_eq!(
            sections.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(),
            ["s2", "s1"]
        );
        assert_eq!(sections[1].text, "Text s1");

        delete_book(&db, "b1").await.unwrap();

        assert!(get_book(&db, "b1").await.is_err());
        assert!(book_sections(&db, "b1").await.unwrap().is_empty());
        assert!(notes_for_book(&db, "b1").await.unwrap().is_empty());
        assert_eq!(book_counts(&db, "b2").await.unwrap(), (1, 1));
    }

    #[tokio::test]
    async fn delete_book_rolls_back_cascade_on_failure() {
        let db = test_db().await;
        insert_book(&db, book("b1"), vec![section("s1", "b1", None, 0)])
            .await
            .unwrap();
        insert_note(&db, note("n1", "b1", "done")).await.unwrap();
        let mut raw_db = db.clone();
        toasty::sql::statement(
            "CREATE TRIGGER fail_book_delete BEFORE DELETE ON books WHEN OLD.id = 'b1' \
             BEGIN SELECT RAISE(ABORT, 'forced failure'); END",
        )
        .exec(&mut raw_db)
        .await
        .unwrap();

        assert!(delete_book(&db, "b1").await.is_err());

        assert_eq!(book_counts(&db, "b1").await.unwrap(), (1, 1));
        assert!(get_book(&db, "b1").await.is_ok());
    }

    #[tokio::test]
    async fn fails_only_interrupted_notes() {
        let db = test_db().await;
        insert_note(&db, note("running", "b1", "generating"))
            .await
            .unwrap();
        insert_note(&db, note("finished", "b1", "done"))
            .await
            .unwrap();
        insert_note(&db, note("stopped", "b1", "cancelled"))
            .await
            .unwrap();

        assert_eq!(fail_interrupted_notes(&db).await.unwrap(), 1);
        assert_eq!(fail_interrupted_notes(&db).await.unwrap(), 0);

        assert_eq!(get_note(&db, "running").await.unwrap().status, "failed");
        assert_eq!(get_note(&db, "finished").await.unwrap().status, "done");
        assert_eq!(get_note(&db, "stopped").await.unwrap().status, "cancelled");
    }
}
