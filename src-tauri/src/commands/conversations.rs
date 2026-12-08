//! Conversation / message commands and Markdown export.

use serde::Serialize;
use specta::Type;
use tauri::State;
use toasty::Db;

use super::providers::ModelRef;
use crate::db::models::{Conversation, Message, MessagePart, MessageRole};
use crate::db::repo;
use crate::error::{AppError, AppResult};
use crate::text::clean_title;

/// A conversation as shown in the chat list.
#[derive(Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ConversationDto {
    pub id: String,
    pub title: String,
    pub pinned: bool,
    /// Unix milliseconds.
    pub created_at: f64,
    /// Unix milliseconds.
    pub updated_at: f64,
    pub model: Option<ModelRef>,
}

/// A persisted message; `parts` keep the order in which they were streamed.
#[derive(Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct MessageDto {
    pub id: String,
    pub conversation_id: String,
    pub role: MessageRole,
    pub parts: Vec<MessagePart>,
    /// Unix milliseconds.
    #[specta(type = specta_typescript::Number)]
    pub created_at: i64,
}

impl From<Conversation> for ConversationDto {
    fn from(c: Conversation) -> Self {
        Self {
            id: c.id,
            title: c.title,
            pinned: c.pinned,
            created_at: c.created_at as f64,
            updated_at: c.updated_at as f64,
            model: ModelRef::from_columns(c.model_provider_id, c.model),
        }
    }
}

impl From<Message> for MessageDto {
    fn from(m: Message) -> Self {
        Self {
            id: m.id,
            conversation_id: m.conversation_id,
            role: m.role,
            parts: m.parts.0,
            created_at: m.created_at,
        }
    }
}

#[tauri::command]
#[specta::specta]
pub async fn list_conversations(db: State<'_, Db>) -> AppResult<Vec<ConversationDto>> {
    let list = repo::list_conversations(&db).await?;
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
    repo::set_conversation_title(&db, &id, title).await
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
    let msgs = repo::list_messages(&db, &conversation_id).await?;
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
        repo::list_conversations(&db).await?
    } else {
        repo::search_conversations(&db, needle).await?
    };
    Ok(list.into_iter().map(Into::into).collect())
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
    let markdown = transcript(&conv, &repo::list_messages(&db, &id).await?);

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
    let path = path.into_path().map_err(|e| AppError::Io(e.to_string()))?;
    tokio::fs::write(&path, markdown).await?;
    Ok(Some(path.display().to_string()))
}

/// Renders answers in streamed order; reasoning is omitted, tool calls are summarized.
fn transcript(conv: &Conversation, messages: &[Message]) -> String {
    let mut out = format!("# {}\n", conv.title);
    for m in messages {
        if m.role == MessageRole::User {
            out.push_str("\n## You\n\n");
            let start = out.len();
            for part in m.parts.iter() {
                if let MessagePart::Text { text } = part {
                    out.push_str(text);
                }
            }
            out.truncate(start + out[start..].trim_end().len());
            out.push('\n');
            continue;
        }
        out.push_str("\n## Assistant\n\n");
        for part in m.parts.iter() {
            match part {
                MessagePart::Text { text } => {
                    out.push_str(text.trim_end());
                    out.push_str("\n\n");
                }
                MessagePart::Tool {
                    name,
                    result,
                    is_error,
                    ..
                } => {
                    let status = match (result, is_error) {
                        (None, _) => "interrupted",
                        (Some(_), true) => "failed",
                        (Some(_), false) => "done",
                    };
                    out.push_str(&format!("> Tool `{name}` ({status})\n\n"));
                }
                MessagePart::Reasoning { .. } => {}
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

    fn message(role: MessageRole, parts: Vec<MessagePart>) -> Message {
        Message {
            id: "m".into(),
            conversation_id: "c1".into(),
            role,
            parts: parts.into(),
            created_at: 0,
        }
    }

    fn text(text: &str) -> MessagePart {
        MessagePart::Text { text: text.into() }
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
        let out = transcript(
            &conv,
            &[
                message(MessageRole::User, vec![text("Weather?")]),
                message(
                    MessageRole::Assistant,
                    vec![
                        MessagePart::Reasoning {
                            text: "hidden".into(),
                        },
                        text("Checking."),
                        MessagePart::Tool {
                            id: "t1".into(),
                            name: "weather".into(),
                            arguments: "{}".into(),
                            result: Some("sunny".into()),
                            is_error: false,
                        },
                        text("Sunny."),
                    ],
                ),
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
        assert_eq!(clean_title(&"x".repeat(500)).unwrap().len(), 200);
    }

    #[test]
    fn slugs_are_safe_file_names() {
        assert_eq!(slugify("Hello, World!"), "hello-world");
        assert_eq!(slugify("???"), "chat");
        assert_eq!(slugify(&format!("{}-b", "a".repeat(59))), "a".repeat(59));
    }
}
