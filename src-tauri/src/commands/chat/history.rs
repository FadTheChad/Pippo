//! Prepare only the newest complete exchanges that fit the model's input window.

use rig::completion::Message as RigMessage;
use rig::message::{
    AssistantContent, AssistantMessage, ToolCall as RigToolCall, ToolFunction, ToolName,
    ToolResult as RigToolResult, ToolResultContent,
};
use toasty::Db;

use crate::ai::library;
use crate::db::models::{MessagePart, MessageRole};
use crate::db::repo;
use crate::error::{AppError, AppResult};

const PAGE_SIZE: usize = 16;
const MESSAGE_OVERHEAD: usize = 32;
// Even after removing every tool, the serialized parts array costs two bytes.
const MIN_MESSAGE: usize = MESSAGE_OVERHEAD + 2;

pub(super) struct PromptBudget {
    window: usize,
    tool_reserve: usize,
    project: bool,
}

pub(super) struct Prepared {
    pub history: Vec<RigMessage>,
    pub tool_budget: usize,
    pub replacing: bool,
    pub is_first: bool,
}

impl PromptBudget {
    pub(super) fn new(window: usize, project: bool, has_books: bool) -> Self {
        Self {
            window,
            tool_reserve: if project || has_books { window / 3 } else { 0 },
            project,
        }
    }

    pub(super) fn prompt_limit(&self) -> usize {
        self.window - self.tool_reserve
    }

    pub(super) async fn prepare(
        self,
        db: &Db,
        conversation_id: &str,
        retry: Option<&str>,
        prompt_bytes: usize,
        replay_books: bool,
    ) -> AppResult<Prepared> {
        let mut before = match retry {
            Some(id) => repo::replacement_sequence(db, conversation_id, id).await?,
            None => None,
        };
        let replacing = before.is_some();
        let available = self
            .prompt_limit()
            .checked_sub(prompt_bytes)
            .ok_or_else(|| {
                AppError::Invalid(
                    "Message too long for this model. Shorten it or choose another model.".into(),
                )
            })?;
        // Reserve half the window for project tools, except when the explicit
        // prompt itself needs that space. Only history is subject to this floor.
        let floor = if self.project {
            self.window / 2 - self.tool_reserve
        } else {
            0
        };
        let allowance = available.saturating_sub(floor);
        let mut remaining = allowance;
        let mut is_first = true;
        if remaining < MIN_MESSAGE {
            is_first = !repo::has_history(db, conversation_id, before).await?;
        }
        let mut messages = Vec::new();
        let mut complete = 0;
        let mut used = 0;
        'pages: while remaining >= MIN_MESSAGE {
            let limit = PAGE_SIZE.min(remaining / MIN_MESSAGE);
            let page = repo::history_page(db, conversation_id, before, limit).await?;
            let last = page.len() < limit;
            for (sequence, role, parts) in page {
                is_first = false;
                before = Some(
                    sequence
                        .ok_or_else(|| AppError::Database("Missing message sequence".into()))?,
                );
                let mut parts = parts.0;
                filter_history(&mut parts, self.project, replay_books);
                let Some(left) = remaining.checked_sub(message_cost(&parts)?) else {
                    break 'pages;
                };
                remaining = left;
                messages.push((role, parts));
                // A page can split an exchange. Only commit a suffix (and its
                // cost) once we reach its user, never an orphaned assistant.
                if role == MessageRole::User {
                    complete = messages.len();
                    used = allowance - remaining;
                }
                if remaining < MIN_MESSAGE {
                    break 'pages;
                }
            }
            if last {
                break;
            }
        }

        messages.truncate(complete);
        let mut history = Vec::with_capacity(complete);
        for (role, parts) in messages.into_iter().rev() {
            message_history(role, parts, &mut history);
        }
        let tool_budget = if self.project {
            library::project_output_bytes(self.window - prompt_bytes - used)
        } else {
            self.tool_reserve
        };
        Ok(Prepared {
            history,
            tool_budget,
            replacing,
            is_first,
        })
    }
}

/// Count escaped UTF-8 bytes without allocating a serialized copy of each message.
fn message_cost(parts: &[MessagePart]) -> AppResult<usize> {
    struct Counter(usize);
    impl std::io::Write for Counter {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0 += bytes.len();
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut cost = Counter(MESSAGE_OVERHEAD);
    serde_json::to_writer(&mut cost, parts).map_err(|e| AppError::Invalid(e.to_string()))?;
    Ok(cost.0)
}

/// Local code is not evidence of current contents. Replay only a compact
/// receipt when a project is attached; skip saved context and replacement text.
fn filter_history(parts: &mut Vec<MessagePart>, project: bool, books: bool) {
    #[derive(serde::Deserialize)]
    struct Decision {
        status: String,
        applied: bool,
        path: String,
        #[serde(default)]
        created: bool,
    }
    parts.retain_mut(|part| {
        let MessagePart::Tool { name, result, .. } = part else { return true };
        if !name.starts_with("project_") {
            return books;
        }
        if !project || !matches!(name.as_str(), "project_edit" | "project_write") {
            return false;
        }
        let Some(decision) = result.as_deref().and_then(|s| serde_json::from_str::<Decision>(s).ok()) else {
            return false;
        };
        let action = match (decision.status.as_str(), decision.applied) {
            ("applied", true) if decision.created => "Created",
            ("applied", true) => "Edited",
            ("declined", false) => "Declined",
            ("conflict", false) => "Not applied",
            _ => return false,
        };
        *part = MessagePart::Text {
            text: format!("\n[Past project action: {action} {:?}. Verify the current folder and file before relying on it.]\n", decision.path),
        };
        true
    });
}

fn message_history(role: MessageRole, parts: Vec<MessagePart>, history: &mut Vec<RigMessage>) {
    match role {
        MessageRole::User => {
            let content = parts
                .into_iter()
                .filter_map(|part| match part {
                    MessagePart::Text { text } => Some(rig::message::UserContent::text(text)),
                    _ => None,
                })
                .collect::<Vec<_>>();
            if !content.is_empty() {
                history.push(RigMessage::User { content });
            }
        }
        MessageRole::Assistant => assistant_history(parts, history),
    }
}

/// Rebuilds provider history, placing tool results between the assistant turn
/// that requested them and any text/reasoning produced afterwards.
fn assistant_history(parts: Vec<MessagePart>, history: &mut Vec<RigMessage>) {
    let mut assistant = Vec::new();
    let mut results = Vec::new();

    for part in parts {
        match part {
            MessagePart::Text { text } if !text.is_empty() => {
                if !results.is_empty() {
                    flush_assistant_turn(history, &mut assistant, &mut results);
                }
                assistant.push(AssistantContent::text(text));
            }
            MessagePart::Reasoning { text } if !text.is_empty() => {
                if !results.is_empty() {
                    flush_assistant_turn(history, &mut assistant, &mut results);
                }
                assistant.push(AssistantContent::reasoning(text));
            }
            // Never replay a cancelled call for which we didn't receive a result.
            MessagePart::Tool {
                id,
                name,
                arguments,
                result: Some(text),
                is_error,
            } => {
                if name == "selected_source" || name.starts_with("project_") {
                    continue;
                }
                let Ok(name) = ToolName::new(name) else {
                    continue;
                };
                let call = RigToolCall::from_wire(id, ToolFunction::parse(name, &arguments));
                let mut result = call.result(vec![ToolResultContent::text(text)]);
                result.is_error = is_error;
                assistant.push(AssistantContent::ToolCall(call));
                results.push(result);
            }
            _ => {}
        }
    }
    flush_assistant_turn(history, &mut assistant, &mut results);
}

fn flush_assistant_turn(
    history: &mut Vec<RigMessage>,
    assistant: &mut Vec<AssistantContent>,
    results: &mut Vec<RigToolResult>,
) {
    if !assistant.is_empty() {
        history.push(RigMessage::Assistant(AssistantMessage::new(
            std::mem::take(assistant),
        )));
    }
    if !results.is_empty() {
        history.push(RigMessage::tool_results(std::mem::take(results)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::message_parts::RunRecord;
    use crate::runs::StreamEvent;
    use rig::message::UserContent;

    async fn add(db: &Db, chat: &str, id: &str, role: MessageRole, text: &str) {
        repo::add_message(
            db,
            id.into(),
            chat,
            role,
            vec![MessagePart::Text { text: text.into() }],
        )
        .await
        .unwrap();
    }

    fn user_text(message: &RigMessage) -> &str {
        let RigMessage::User { content } = message else {
            panic!("expected user")
        };
        let UserContent::Text(text) = &content[0] else {
            panic!("expected text")
        };
        &text.text
    }

    #[tokio::test]
    async fn rebuilds_a_split_exchange_in_sequence_order_and_rejects_stale_retries() {
        let db = crate::db::open_url("sqlite::memory:").await.unwrap();
        let chat = repo::create_conversation(&db).await.unwrap().id;
        let other = repo::create_conversation(&db).await.unwrap().id;
        add(&db, &other, "other", MessageRole::User, "foreign").await;
        add(&db, &chat, "first", MessageRole::User, "question").await;
        add(&db, &chat, "reply", MessageRole::Assistant, "answer").await;
        for n in 1..PAGE_SIZE {
            let id = format!("followup-{n}");
            add(&db, &chat, &id, MessageRole::User, &id).await;
        }
        add(&db, &chat, "retry", MessageRole::User, "old question").await;
        add(&db, &chat, "last", MessageRole::Assistant, "old answer").await;
        let prepared = PromptBudget::new(4096, false, false)
            .prepare(&db, &chat, Some("retry"), 1, false)
            .await
            .unwrap();
        assert!(prepared.replacing && !prepared.is_first);
        assert_eq!(prepared.history.len(), PAGE_SIZE + 1);
        assert_eq!(user_text(&prepared.history[0]), "question");
        let RigMessage::Assistant(answer) = &prepared.history[1] else {
            panic!("expected answer")
        };
        assert!(
            matches!(&answer.content[0], AssistantContent::Text(text) if text.text == "answer")
        );
        for (n, message) in prepared.history[2..].iter().enumerate() {
            assert_eq!(user_text(message), format!("followup-{}", n + 1));
        }
        for invalid in ["first", "last"] {
            assert!(matches!(
                PromptBudget::new(64, false, false)
                    .prepare(&db, &chat, Some(invalid), 64, false)
                    .await,
                Err(AppError::Invalid(_))
            ));
        }
    }

    #[tokio::test]
    async fn missing_retry_can_start_a_chat_and_omitting_history_does_not_retitle_it() {
        let db = crate::db::open_url("sqlite::memory:").await.unwrap();
        let chat = repo::create_conversation(&db).await.unwrap().id;
        let budget = || PromptBudget::new(300, false, true);
        let first = budget()
            .prepare(&db, &chat, Some("pending"), 200, false)
            .await
            .unwrap();
        assert!(first.is_first && !first.replacing);
        assert_eq!(first.tool_budget, 100);
        add(&db, &chat, "pending", MessageRole::User, "persisted").await;
        let next = budget()
            .prepare(&db, &chat, Some("new"), 200, false)
            .await
            .unwrap();
        assert!(!next.is_first && !next.replacing && next.history.is_empty());
        let retry = budget()
            .prepare(&db, &chat, Some("pending"), 200, false)
            .await
            .unwrap();
        assert!(retry.replacing && retry.is_first && retry.history.is_empty());
        assert!(matches!(
            budget().prepare(&db, &chat, None, 201, false).await,
            Err(AppError::Invalid(_))
        ));
    }

    #[tokio::test]
    async fn incomplete_older_exchange_returns_its_entire_cost_to_project_tools() {
        let db = crate::db::open_url("sqlite::memory:").await.unwrap();
        let chat = repo::create_conversation(&db).await.unwrap().id;
        add(&db, &chat, "older", MessageRole::User, &"x".repeat(300)).await;
        add(&db, &chat, "reply", MessageRole::Assistant, "partial").await;
        let text = "é\n\"";
        add(&db, &chat, "recent", MessageRole::User, text).await;
        let prepared = PromptBudget::new(600, true, false)
            .prepare(&db, &chat, None, 80, false)
            .await
            .unwrap();
        assert_eq!(prepared.history.len(), 1);
        assert_eq!(user_text(&prepared.history[0]), text);
        let cost = serde_json::to_vec(&[MessagePart::Text { text: text.into() }])
            .unwrap()
            .len()
            + 32;
        assert_eq!(
            prepared.tool_budget,
            library::project_output_bytes(600 - 80 - cost)
        );
        let large = PromptBudget::new(600, true, false)
            .prepare(&db, &chat, None, 400, false)
            .await
            .unwrap();
        assert!(!large.is_first && large.history.is_empty());
        assert_eq!(large.tool_budget, library::project_output_bytes(200));
    }

    #[tokio::test]
    async fn stops_before_decoding_unused_pages_when_history_hits_the_project_floor() {
        let db = crate::db::open_url("sqlite::memory:").await.unwrap();
        let chat = repo::create_conversation(&db).await.unwrap().id;
        add(&db, &chat, "unused", MessageRole::User, "old").await;
        add(&db, &chat, "recent", MessageRole::User, "new").await;
        // A malformed older body would fail any fetch that included it.
        toasty::sql::statement("UPDATE messages SET parts = '[{}]' WHERE id = 'unused'")
            .exec(&mut db.clone())
            .await
            .unwrap();
        let cost = serde_json::to_vec(&[MessagePart::Text { text: "new".into() }])
            .unwrap()
            .len()
            + 32;
        let prepared = PromptBudget::new(600, true, false)
            .prepare(&db, &chat, None, 300 - cost, false)
            .await
            .unwrap();
        assert_eq!(user_text(&prepared.history[0]), "new");
        assert_eq!(prepared.tool_budget, library::project_output_bytes(300));
    }

    fn replay(parts: Vec<MessagePart>) -> Vec<RigMessage> {
        let mut history = Vec::new();
        assistant_history(parts, &mut history);
        history
    }

    #[test]
    fn model_sees_only_action_summaries_with_an_attached_project() {
        let mut parts = vec![MessagePart::Tool {
            id: "t".into(),
            name: "project_edit".into(),
            arguments: r#"{"new":"private"}"#.into(),
            result: Some(r#"{"path":"index.html","status":"applied","applied":true}"#.into()),
            is_error: false,
        }];
        let mut detached = parts.clone();
        filter_history(&mut detached, false, true);
        assert!(detached.is_empty());
        filter_history(&mut parts, true, false);
        let history = format!("{:?}", replay(parts));
        assert!(history.contains("Edited") && history.contains("index.html"));
        assert!(!history.contains("private"));
    }

    #[test]
    fn project_calls_and_results_stay_out_of_future_turns() {
        let history = replay(vec![MessagePart::Tool {
            id: "edit".into(),
            name: "project_edit".into(),
            arguments: r#"{"old":"private"}"#.into(),
            result: Some(
                r#"{"path":"secret","status":"applied","applied":true,"after":"private"}"#.into(),
            ),
            is_error: false,
        }]);
        assert!(history.is_empty());
    }

    #[test]
    fn replays_ordered_tool_calls_and_results() {
        let mut record = RunRecord::default();
        record.push(&StreamEvent::TextDelta {
            text: "before".into(),
        });
        record.push(&StreamEvent::ToolCall {
            id: "t1".into(),
            name: "lookup".into(),
            arguments: r#"{"query":"x"}"#.into(),
        });
        record.push(&StreamEvent::ToolResult {
            id: "t1".into(),
            result: "found".into(),
            is_error: false,
        });
        record.push(&StreamEvent::TextDelta {
            text: "after".into(),
        });
        let history = replay(record.parts);

        assert_eq!(history.len(), 3);
        let RigMessage::Assistant(before) = &history[0] else {
            panic!("expected assistant tool turn");
        };
        assert_eq!(before.content.len(), 2);
        assert!(matches!(
            &before.content[0],
            AssistantContent::Text(text) if text.text == "before"
        ));
        let AssistantContent::ToolCall(call) = &before.content[1] else {
            panic!("expected tool call");
        };
        assert_eq!(call.id.to_string(), "t1");
        assert_eq!(call.function.name.as_str(), "lookup");
        assert_eq!(call.function.arguments["query"], "x");

        let RigMessage::User { content } = &history[1] else {
            panic!("expected tool result turn");
        };
        assert_eq!(content.len(), 1);
        let UserContent::ToolResult(result) = &content[0] else {
            panic!("expected tool result");
        };
        assert_eq!(result.call.to_string(), "t1");
        assert_eq!(result.name.as_str(), "lookup");
        assert_eq!(result.content, vec![ToolResultContent::text("found")]);
        assert!(!result.is_error);

        let RigMessage::Assistant(after) = &history[2] else {
            panic!("expected final assistant turn");
        };
        assert_eq!(after.content.len(), 1);
        assert!(matches!(
            &after.content[0],
            AssistantContent::Text(text) if text.text == "after"
        ));
    }

    #[test]
    fn replays_reasoning_and_failed_tools_in_order() {
        let history = replay(vec![
            MessagePart::Reasoning {
                text: "thinking".into(),
            },
            MessagePart::Tool {
                id: "t1".into(),
                name: "lookup".into(),
                arguments: "{}".into(),
                result: Some("not found".into()),
                is_error: true,
            },
            MessagePart::Text {
                text: "answer".into(),
            },
        ]);

        assert_eq!(history.len(), 3);
        let RigMessage::Assistant(call_turn) = &history[0] else {
            panic!("expected assistant tool turn");
        };
        assert_eq!(call_turn.content.len(), 2);
        assert!(matches!(
            &call_turn.content[0],
            AssistantContent::Reasoning(reasoning) if reasoning.text == "thinking"
        ));
        assert!(matches!(
            &call_turn.content[1],
            AssistantContent::ToolCall(_)
        ));

        let RigMessage::User { content } = &history[1] else {
            panic!("expected tool result turn");
        };
        let UserContent::ToolResult(result) = &content[0] else {
            panic!("expected tool result");
        };
        assert!(result.is_error);

        let RigMessage::Assistant(answer) = &history[2] else {
            panic!("expected final assistant turn");
        };
        assert_eq!(answer.content.len(), 1);
        assert!(matches!(
            &answer.content[0],
            AssistantContent::Text(text) if text.text == "answer"
        ));
    }

    #[test]
    fn unfinished_calls_do_not_hide_partial_reasoning_or_text() {
        let history = replay(vec![
            MessagePart::Reasoning {
                text: "thinking".into(),
            },
            MessagePart::Tool {
                id: "unfinished".into(),
                name: "lookup".into(),
                arguments: "{}".into(),
                result: None,
                is_error: false,
            },
            MessagePart::Text {
                text: "answer".into(),
            },
        ]);
        assert_eq!(history.len(), 1);
        let RigMessage::Assistant(assistant) = &history[0] else {
            panic!("expected assistant turn");
        };
        assert_eq!(assistant.content.len(), 2);
        assert!(matches!(
            &assistant.content[0],
            AssistantContent::Reasoning(reasoning) if reasoning.text == "thinking"
        ));
        assert!(matches!(
            &assistant.content[1],
            AssistantContent::Text(text) if text.text == "answer"
        ));
    }
}
