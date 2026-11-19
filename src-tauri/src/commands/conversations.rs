//! Conversation / message CRUD commands.

use tauri::State;
use toasty::Db;

use super::dto::{ConversationDto, MessageDto};
use crate::ai::record::{stored_parts, StoredPart};
use crate::db::models::{Conversation, StoredMessage};
use crate::db::repo;
use crate::error::{AppError, AppResult};

const TITLE_MAX_CHARS: usize = 200;

#[tauri::command]
#[specta::specta]
pub async fn list_conversations(db: State<'_, Db>) -> AppResult<Vec<ConversationDto>> {
    let list = repo::all_conversations(&db).await?;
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
    let title = clean_title(&title)?;
    let mut conv = repo::get_conversation(&db, &id).await?;
    let mut db = db.inner().clone();
    conv.update().title(title).exec(&mut db).await?;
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
    repo::delete_conversation(&db, &id).await
}

#[tauri::command]
#[specta::specta]
pub async fn get_messages(
    conversation_id: String,
    db: State<'_, Db>,
) -> AppResult<Vec<MessageDto>> {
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
    repo::delete_messages_from(&db, &conversation_id, &message_id).await
}

/// Case-insensitive match on title or any message content.
#[tauri::command]
#[specta::specta]
pub async fn search_conversations(
    query: String,
    db: State<'_, Db>,
) -> AppResult<Vec<ConversationDto>> {
    let needle = query.trim();
    let list = if needle.is_empty() {
        repo::all_conversations(&db).await?
    } else {
        repo::search_conversations(&db, needle).await?
    };
    Ok(list.into_iter().map(Into::into).collect())
}

/// Markdown transcript of a conversation.
#[tauri::command]
#[specta::specta]
pub async fn export_conversation(id: String, db: State<'_, Db>) -> AppResult<String> {
    let conv = repo::get_conversation(&db, &id).await?;
    let messages = repo::messages(&db, &id).await?;
    Ok(transcript(&conv, &messages))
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

    let conv = repo::get_conversation(&db, &id).await?;
    let markdown = transcript(&conv, &repo::messages(&db, &id).await?);

    // The callback form keeps the async runtime free while the dialog is open.
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .set_file_name(format!("{}.md", slugify(&conv.title)))
        .add_filter("Markdown", &["md"])
        .save_file(move |path| {
            let _ = tx.send(path);
        });
    let Some(path) = rx.await.ok().flatten() else {
        return Ok(None);
    };
    let path = path
        .into_path()
        .map_err(|e| AppError::Invalid(e.to_string()))?;
    tokio::fs::write(&path, markdown)
        .await
        .map_err(|e| AppError::Invalid(format!("could not write file: {e}")))?;
    Ok(Some(path.display().to_string()))
}

fn clean_title(title: &str) -> AppResult<String> {
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    if title.is_empty() {
        return Err(AppError::Invalid("title cannot be empty".into()));
    }
    Ok(title.chars().take(TITLE_MAX_CHARS).collect())
}

/// Renders answers in streamed order; reasoning is omitted, tool calls are summarized.
fn transcript(conv: &Conversation, messages: &[StoredMessage]) -> String {
    let mut out = format!("# {}\n", conv.title);
    for m in messages {
        if m.role == "user" {
            out.push_str(&format!("\n## You\n\n{}\n", m.content.trim_end()));
            continue;
        }
        out.push_str("\n## Assistant\n\n");
        let parts = stored_parts(&m.content, m.reasoning.as_deref(), m.tool_calls.as_deref());
        for part in parts {
            match part {
                StoredPart::Text { text } => {
                    out.push_str(text.trim_end());
                    out.push_str("\n\n");
                }
                StoredPart::Tool(tool) => {
                    let status = match (&tool.result, tool.is_error) {
                        (None, _) => "interrupted",
                        (Some(_), true) => "failed",
                        (Some(_), false) => "done",
                    };
                    out.push_str(&format!("> Tool `{}` ({status})\n\n", tool.name));
                }
                StoredPart::Reasoning { .. } => {}
            }
        }
        out.truncate(out.trim_end().len());
        out.push('\n');
    }
    out
}

fn slugify(s: &str) -> String {
    let slug = s
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    let slug: String = slug.chars().take(60).collect();
    let slug = slug.trim_end_matches('-');
    if slug.is_empty() {
        "chat".into()
    } else {
        slug.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(role: &str, content: &str, tool_calls: Option<&str>) -> StoredMessage {
        StoredMessage {
            id: content.into(),
            conversation_id: "c1".into(),
            role: role.into(),
            content: content.into(),
            reasoning: Some("hidden".into()),
            tool_calls: tool_calls.map(Into::into),
            created_at: 0,
        }
    }

    #[test]
    fn transcript_keeps_order_and_hides_reasoning() {
        let conv = Conversation {
            id: "c1".into(),
            title: "Trip".into(),
            pinned: false,
            created_at: 0,
            updated_at: 0,
            model_provider_id: None,
            model: None,
        };
        let parts = r#"{"version":1,"parts":[{"type":"reasoning","text":"hidden"},{"type":"text","text":"Checking."},{"type":"tool","id":"t1","name":"weather","arguments":"{}","result":"sunny","isError":false},{"type":"text","text":"Sunny."}]}"#;
        let out = transcript(
            &conv,
            &[
                message("user", "Weather?", None),
                message("assistant", "Checking.Sunny.", Some(parts)),
            ],
        );
        assert_eq!(
            out,
            "# Trip\n\n## You\n\nWeather?\n\n## Assistant\n\nChecking.\n\n> Tool `weather` (done)\n\nSunny.\n"
        );
    }

    #[test]
    fn titles_are_trimmed_collapsed_and_required() {
        assert_eq!(clean_title("  a \n b ").unwrap(), "a b");
        assert!(clean_title(" \t ").is_err());
        assert_eq!(
            clean_title(&"x".repeat(500)).unwrap().len(),
            TITLE_MAX_CHARS
        );
    }

    #[test]
    fn slugs_are_safe_file_names() {
        assert_eq!(slugify("Hello, World!"), "hello-world");
        assert_eq!(slugify("???"), "chat");
        assert_eq!(slugify(&format!("{}-b", "a".repeat(59))), "a".repeat(59));
    }
}
