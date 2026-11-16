use rig::completion::Message as RigMessage;
use tauri::{ipc::Channel, State};
use toasty::Db;

use crate::ai::cancel::{CancelFlag, CancelRegistry};
use crate::ai::record::RunRecord;
use crate::ai::{AiService, StreamEvent};
use crate::db::models::AiConfig;
use crate::db::repo;
use crate::error::{AppError, AppResult};

const TITLE_MAX_CHARS: usize = 48;

/// Persists the user message, streams the reply and persists it too.
/// Failures are also delivered as a final `error` event on the channel.
#[tauri::command]
#[specta::specta]
pub async fn send_message(
    request_id: String,
    conversation_id: String,
    text: String,
    user_message_id: String,
    assistant_message_id: String,
    channel: Channel<StreamEvent>,
    db: State<'_, Db>,
    ai: State<'_, AiService>,
    registry: State<'_, CancelRegistry>,
) -> AppResult<()> {
    let flag = registry.register(&request_id);
    let result = run(
        &conversation_id,
        text,
        MessageIds { user: user_message_id, assistant: assistant_message_id },
        &channel,
        &db,
        &ai,
        flag.clone(),
    )
    .await;
    registry.remove(&request_id);

    let event = match &result {
        Ok(()) if flag.is_cancelled() => StreamEvent::Cancelled,
        Ok(()) => StreamEvent::Done,
        Err(err) => StreamEvent::Error { kind: err.kind().to_string(), message: err.to_string() },
    };
    let _ = channel.send(event);
    result
}

#[tauri::command]
#[specta::specta]
pub fn cancel_message(request_id: String, registry: State<'_, CancelRegistry>) {
    registry.cancel(&request_id);
}

/// Ids chosen by the frontend so its local state matches the database without a refetch.
struct MessageIds {
    user: String,
    assistant: String,
}

async fn run(
    conversation_id: &str,
    text: String,
    ids: MessageIds,
    channel: &Channel<StreamEvent>,
    db: &Db,
    ai: &AiService,
    flag: CancelFlag,
) -> AppResult<()> {
    let config = load_config(db).await?;
    let conv = repo::get_conversation(db, conversation_id).await?;

    let history: Vec<RigMessage> = repo::messages(db, conversation_id)
        .await?
        .into_iter()
        .filter_map(|m| match m.role.as_str() {
            "user" => Some(RigMessage::user(m.content)),
            "assistant" => Some(RigMessage::assistant(m.content)),
            _ => None,
        })
        .collect();
    let is_first = history.is_empty();

    repo::add_message(db, ids.user, conversation_id, "user", text.clone(), None, None).await?;
    auto_title(db, conv, &text, is_first, channel).await?;

    let mut record = RunRecord::default();
    let result = ai
        .stream_response(&config, history, text, flag, channel, &mut record)
        .await;

    // Keep whatever was produced, even on cancel or mid-stream failure.
    let reasoning = record.reasoning();
    let tool_calls = record.tool_calls_json();
    if !record.text.is_empty() || reasoning.is_some() || tool_calls.is_some() {
        repo::add_message(
            db,
            ids.assistant,
            conversation_id,
            "assistant",
            record.text.clone(),
            reasoning,
            tool_calls,
        )
        .await?;
    }
    repo::touch_conversation(db, conversation_id).await?;
    result
}

/// Titles a fresh conversation after its first user message and bumps `updated_at`.
async fn auto_title(
    db: &Db,
    mut conv: crate::db::models::Conversation,
    text: &str,
    is_first: bool,
    channel: &Channel<StreamEvent>,
) -> AppResult<()> {
    let mut db = db.clone();
    let now = repo::now_ms();
    if is_first && conv.title == repo::DEFAULT_TITLE {
        let title = make_title(text);
        if !title.is_empty() {
            conv.update().title(title.clone()).updated_at(now).exec(&mut db).await?;
            let _ = channel.send(StreamEvent::TitleUpdated { title });
            return Ok(());
        }
    }
    conv.update().updated_at(now).exec(&mut db).await?;
    Ok(())
}

/// First ~48 chars, whitespace collapsed, with an ellipsis when cut.
fn make_title(text: &str) -> String {
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.chars().count() <= TITLE_MAX_CHARS {
        return collapsed;
    }
    let cut: String = collapsed.chars().take(TITLE_MAX_CHARS).collect();
    format!("{}…", cut.trim_end())
}

pub(super) async fn load_config(db: &Db) -> AppResult<AiConfig> {
    let mut db = db.clone();
    AiConfig::all()
        .first()
        .exec(&mut db)
        .await?
        .ok_or(AppError::NotConfigured)
}
