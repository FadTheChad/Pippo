//! Conversation / message commands and Markdown export.

use serde::Serialize;
use specta::Type;
use tauri::State;
use toasty::Db;

use super::providers::ModelRef;
use crate::db::models::{Conversation, Message, MessagePart, MessageRole};
use crate::db::repo;
use crate::error::AppResult;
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
pub async fn rename_conversation(
    id: String,
    title: String,
    db: State<'_, Db>,
) -> AppResult<String> {
    let title = clean_title(&title)?;
    repo::set_conversation_title(&db, &id, title.clone()).await?;
    Ok(title)
}

#[tauri::command]
#[specta::specta]
pub async fn set_conversation_pinned(id: String, pinned: bool, db: State<'_, Db>) -> AppResult<()> {
    repo::set_pinned(&db, &id, pinned).await
}

#[tauri::command]
#[specta::specta]
pub async fn delete_conversation(
    id: String,
    db: State<'_, Db>,
    registry: State<'_, crate::runs::CancelRegistry>,
    projects: State<'_, crate::ai::projects::Projects>,
) -> AppResult<()> {
    let _guard = super::projects::BOOKMARKS.lock().await;
    repo::delete_conversation(&db, &id).await?;
    projects.deleted(&id);
    registry.cancel_owner(&id);
    Ok(())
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

/// A conversation search result with optional message context.
#[derive(Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ConversationSearchHitDto {
    pub conversation: ConversationDto,
    pub message_id: Option<String>,
    pub excerpt: Option<String>,
}

/// Case-insensitive match on title or any message content.
#[tauri::command]
#[specta::specta]
pub async fn search_conversations(
    query: String,
    db: State<'_, Db>,
) -> AppResult<Vec<ConversationSearchHitDto>> {
    let needle = query.trim();
    if needle.is_empty() {
        return Ok(repo::list_conversations(&db)
            .await?
            .into_iter()
            .map(|conversation| ConversationSearchHitDto {
                conversation: conversation.into(),
                message_id: None,
                excerpt: None,
            })
            .collect());
    }
    Ok(repo::search_conversations(&db, needle)
        .await?
        .into_iter()
        .map(|hit| ConversationSearchHitDto {
            conversation: hit.conversation.into(),
            message_id: hit.message_id,
            excerpt: hit.excerpt,
        })
        .collect())
}

#[derive(Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ReplyVersionDto {
    pub id: String,
    /// Original reply time, in Unix milliseconds.
    #[specta(type = specta_typescript::Number)]
    pub created_at: i64,
}

#[tauri::command]
#[specta::specta]
pub async fn reply_versions(
    chat: String,
    user: String,
    db: State<'_, Db>,
) -> AppResult<Vec<ReplyVersionDto>> {
    reply_version_rows(&db, &chat, &user).await
}

async fn reply_version_rows(db: &Db, chat: &str, user: &str) -> AppResult<Vec<ReplyVersionDto>> {
    let rows = repo::reply_variants(db, chat, user).await?;
    Ok(rows
        .into_iter()
        .map(|(id, created_at)| ReplyVersionDto { id, created_at })
        .collect())
}

#[cfg(test)]
#[tokio::test]
async fn reply_versions_are_scoped_and_ordered_without_exposing_content() {
    use crate::db::models::ReplyVariant;
    use serde_json::json;

    let mut db = crate::db::open_url("sqlite::memory:").await.unwrap();
    for (id, chat, user, time) in [
        ("c", "chat", "u", 1_i64),
        ("a", "chat", "u", 2),
        ("b", "chat", "u", 2),
        ("d", "other", "u", 3),
        ("e", "chat", "other", 4),
    ] {
        ReplyVariant::create()
            .id(id)
            .conversation_id(chat)
            .user_id(user)
            .user_text("private")
            .parts(toasty::Json(vec![MessagePart::Reasoning {
                text: "hidden".into(),
            }]))
            .created_at(time)
            .exec(&mut db)
            .await
            .unwrap();
    }
    let versions = reply_version_rows(&db, "chat", "u").await.unwrap();
    assert_eq!(
        serde_json::to_value(versions).unwrap(),
        json!([
            {"id": "b", "createdAt": 2},
            {"id": "a", "createdAt": 2},
            {"id": "c", "createdAt": 1}
        ])
    );
}

#[tauri::command]
#[specta::specta]
pub async fn restore_reply(
    chat: String,
    user: String,
    id: String,
    db: State<'_, Db>,
    registry: State<'_, crate::runs::CancelRegistry>,
) -> AppResult<Vec<MessageDto>> {
    let _lock = registry.register(&repo::new_id(), &chat)?;
    repo::restore_variant(&db, &chat, &user, &id).await?;
    Ok(repo::list_messages(&db, &chat)
        .await?
        .into_iter()
        .map(Into::into)
        .collect())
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
    let conv = repo::get_conversation(&db, &id).await?;
    let markdown = transcript(&conv, &repo::list_messages(&db, &id).await?);

    let Some(path) = super::export::destination(&app, &conv.title, "md").await? else {
        return Ok(None);
    };
    super::export::write(&path, markdown.as_bytes()).await?;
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
                    if name == "selected_source" {
                        if let Some(title) = result
                            .as_deref()
                            .and_then(|raw| serde_json::from_str::<serde_json::Value>(raw).ok())
                            .and_then(|v| v["title"].as_str().map(str::to_owned))
                        {
                            out.push_str(&format!("> Source: {title}\n\n"));
                        }
                        continue;
                    }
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
            sequence: None,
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
}
