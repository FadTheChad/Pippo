//! Conversation / message CRUD commands.

use tauri::State;
use toasty::Db;

use super::dto::{ConversationDto, MessageDto};
use crate::db::models::{Conversation, StoredMessage};
use crate::db::repo;
use crate::error::{AppError, AppResult};

#[tauri::command]
#[specta::specta]
pub async fn list_conversations(db: State<'_, Db>) -> AppResult<Vec<ConversationDto>> {
    let mut list = repo::all_conversations(&db).await?;
    sort_for_list(&mut list);
    Ok(list.into_iter().map(Into::into).collect())
}

#[tauri::command]
#[specta::specta]
pub async fn create_conversation(db: State<'_, Db>) -> AppResult<ConversationDto> {
    Ok(repo::create_conversation(&db).await?.into())
}

#[tauri::command]
#[specta::specta]
pub async fn rename_conversation(id: String, title: String, db: State<'_, Db>) -> AppResult<()> {
    let mut conv = repo::get_conversation(&db, &id).await?;
    let mut db = db.inner().clone();
    conv.update().title(title.trim().to_string()).exec(&mut db).await?;
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn set_conversation_pinned(id: String, pinned: bool, db: State<'_, Db>) -> AppResult<()> {
    let mut conv = repo::get_conversation(&db, &id).await?;
    let mut db = db.inner().clone();
    conv.update().pinned(pinned).exec(&mut db).await?;
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn delete_conversation(id: String, db: State<'_, Db>) -> AppResult<()> {
    let mut db = db.inner().clone();
    StoredMessage::filter_by_conversation_id(&id).delete().exec(&mut db).await?;
    Conversation::filter_by_id(&id).delete().exec(&mut db).await?;
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn get_messages(conversation_id: String, db: State<'_, Db>) -> AppResult<Vec<MessageDto>> {
    let msgs = repo::messages(&db, &conversation_id).await?;
    Ok(msgs.into_iter().map(Into::into).collect())
}

/// Deletes `message_id` and every message after it.
#[tauri::command]
#[specta::specta]
pub async fn delete_messages_from(
    conversation_id: String,
    message_id: String,
    db: State<'_, Db>,
) -> AppResult<()> {
    let msgs = repo::messages(&db, &conversation_id).await?;
    let Some(pos) = msgs.iter().position(|m| m.id == message_id) else {
        return Ok(());
    };
    let mut db = db.inner().clone();
    for m in &msgs[pos..] {
        StoredMessage::filter_by_id(&m.id).delete().exec(&mut db).await?;
    }
    Ok(())
}

/// Case-insensitive match on title or any message content.
#[tauri::command]
#[specta::specta]
pub async fn search_conversations(query: String, db: State<'_, Db>) -> AppResult<Vec<ConversationDto>> {
    let needle = query.trim().to_lowercase();
    let mut list = repo::all_conversations(&db).await?;
    if !needle.is_empty() {
        let mut hits = std::collections::HashSet::new();
        for m in repo::all_messages(&db).await? {
            if m.content.to_lowercase().contains(&needle) {
                hits.insert(m.conversation_id);
            }
        }
        list.retain(|c| c.title.to_lowercase().contains(&needle) || hits.contains(&c.id));
    }
    sort_for_list(&mut list);
    Ok(list.into_iter().map(Into::into).collect())
}

/// Markdown transcript of a conversation.
#[tauri::command]
#[specta::specta]
pub async fn export_conversation(id: String, db: State<'_, Db>) -> AppResult<String> {
    let conv = repo::get_conversation(&db, &id).await?;
    let mut out = format!("# {}\n", conv.title);
    for m in repo::messages(&db, &id).await? {
        let who = if m.role == "user" { "You" } else { "Assistant" };
        out.push_str(&format!("\n**{who}:** {}\n", m.content));
    }
    Ok(out)
}

/// Asks the user where to save, then writes the Markdown transcript there.
/// Returns the chosen path, or `None` when the dialog was dismissed.
#[tauri::command]
#[specta::specta]
pub async fn export_conversation_to_file(
    id: String,
    app: tauri::AppHandle,
    db: State<'_, Db>,
) -> AppResult<Option<String>> {
    use tauri_plugin_dialog::DialogExt;

    let markdown = export_conversation(id.clone(), db.clone()).await?;
    let title = repo::get_conversation(&db, &id).await?.title;
    let picked = app
        .dialog()
        .file()
        .set_file_name(format!("{}.md", slugify(&title)))
        .add_filter("Markdown", &["md"])
        .blocking_save_file();
    let Some(path) = picked else { return Ok(None) };
    let path = path.into_path().map_err(|e| AppError::Invalid(e.to_string()))?;
    tokio::fs::write(&path, markdown)
        .await
        .map_err(|e| AppError::Invalid(format!("could not write file: {e}")))?;
    Ok(Some(path.display().to_string()))
}

fn slugify(s: &str) -> String {
    let slug: String = s
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    let slug: String = slug.chars().take(60).collect();
    if slug.is_empty() { "chat".into() } else { slug }
}

/// Pinned first, then most recently updated.
fn sort_for_list(list: &mut [Conversation]) {
    list.sort_by(|a, b| b.pinned.cmp(&a.pinned).then(b.updated_at.cmp(&a.updated_at)));
}
