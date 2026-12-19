//! Accumulates streamed events into the final assistant message.

use crate::db::models::MessagePart;
use crate::runs::StreamEvent;
use serde_json::{json, Value};

/// What the assistant produced during one run.
#[derive(Debug, Default)]
pub struct RunRecord {
    pub parts: Vec<MessagePart>,
    reasoning_open: bool,
}

impl RunRecord {
    /// Folds one forwarded event into the record.
    pub fn push(&mut self, event: &StreamEvent) {
        match event {
            StreamEvent::TextDelta { text } => {
                self.reasoning_open = false;
                if text.is_empty() {
                    return;
                }
                if let Some(MessagePart::Text { text: part }) = self.parts.last_mut() {
                    part.push_str(text);
                } else {
                    self.parts.push(MessagePart::Text { text: text.clone() });
                }
            }
            StreamEvent::ReasoningDelta { text } => {
                if text.is_empty() {
                    return;
                }
                if self.reasoning_open {
                    if let Some(MessagePart::Reasoning { text: part }) = self.parts.last_mut() {
                        part.push_str(text);
                        return;
                    }
                }
                self.parts
                    .push(MessagePart::Reasoning { text: text.clone() });
                self.reasoning_open = true;
            }
            StreamEvent::ReasoningDone => self.reasoning_open = false,
            StreamEvent::ToolCall {
                id,
                name,
                arguments,
            } => {
                self.reasoning_open = false;
                self.parts.push(MessagePart::Tool {
                    id: id.clone(),
                    name: name.clone(),
                    // Only the activity label and verified decision belong in history.
                    arguments: if name.starts_with("project_") {
                        "{}".into()
                    } else {
                        arguments.clone()
                    },
                    result: None,
                    is_error: false,
                });
            }
            StreamEvent::ToolResult {
                id,
                result,
                is_error,
            } => {
                if let Some(MessagePart::Tool {
                    result: stored,
                    is_error: failed,
                    name,
                    ..
                }) = self.parts.iter_mut().rev().find(
                    |part| matches!(part, MessagePart::Tool { id: call_id, .. } if call_id == id),
                ) {
                    *stored = Some(if name.starts_with("project_") {
                        safe_project_result(name, result, *is_error)
                    } else {
                        result.clone()
                    });
                    *failed = *is_error;
                }
            }
            _ => {}
        }
    }
}

fn safe_project_result(name: &str, result: &str, is_error: bool) -> String {
    const OMITTED: &str = "Project details omitted from history.";
    if is_error || !matches!(name, "project_write" | "project_edit") {
        return OMITTED.into();
    }
    let Ok(value) = serde_json::from_str::<Value>(result) else {
        return OMITTED.into();
    };
    let status = value["status"].as_str();
    let applied = value["applied"].as_bool();
    match (status, applied) {
        (Some("applied"), Some(true)) | (Some("declined" | "conflict"), Some(false)) => {
            json!({"status": status, "applied": applied}).to_string()
        }
        _ => OMITTED.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(id: &str) -> StreamEvent {
        StreamEvent::ToolCall {
            id: id.to_string(),
            name: "lookup".to_string(),
            arguments: r#"{"query":"x"}"#.to_string(),
        }
    }

    #[test]
    fn project_decision_receipts_keep_only_the_safe_outcome() {
        for (status, applied) in [("applied", true), ("declined", false), ("conflict", false)] {
            let receipt = json!({"path":"private.txt", "status":status, "applied":applied,
                "before":"secret", "after":"private"})
            .to_string();
            let sanitized = safe_project_result("project_edit", &receipt, false);
            assert_eq!(
                serde_json::from_str::<Value>(&sanitized).unwrap(),
                json!({"status": status, "applied": applied})
            );
            assert!(!safe_project_result("project_read", &receipt, false).contains(status));
            assert!(!safe_project_result("project_edit", &receipt, true).contains(status));
        }
        let inconsistent = r#"{"status":"applied","applied":false}"#;
        assert!(!safe_project_result("project_write", inconsistent, false).contains("applied"));
    }

    #[test]
    fn project_payloads_are_not_saved() {
        let mut record = RunRecord::default();
        record.push(&StreamEvent::ProjectReview {
            change: crate::ai::projects::ProjectChange {
                path: "private.txt".into(),
                before: Some("private original".into()),
                after: "private edit".into(),
                revision: "private revision".into(),
            },
        });
        record.push(&StreamEvent::ToolCall {
            id: "x".into(),
            name: "project_edit".into(),
            arguments: "private input".into(),
        });
        record.push(&StreamEvent::ToolResult {
            id: "x".into(),
            result: r#"{"path":"secret","status":"applied","applied":true,"after":"private"}"#
                .into(),
            is_error: false,
        });
        let stored = serde_json::to_string(&record.parts).unwrap();
        assert!(stored.contains("project_edit"));
        assert!(stored.contains("applied"));
        assert!(!stored.contains("secret"));
        assert!(!stored.contains("private"));
    }
    #[test]
    fn preserves_text_tool_text_order() {
        let mut record = RunRecord::default();
        record.push(&StreamEvent::TextDelta {
            text: "before".into(),
        });
        record.push(&call("t1"));
        record.push(&StreamEvent::ToolResult {
            id: "t1".into(),
            result: "found".into(),
            is_error: false,
        });
        record.push(&StreamEvent::TextDelta {
            text: "after".into(),
        });

        assert_eq!(
            record.parts,
            vec![
                MessagePart::Text {
                    text: "before".into()
                },
                MessagePart::Tool {
                    id: "t1".into(),
                    name: "lookup".into(),
                    arguments: r#"{"query":"x"}"#.into(),
                    result: Some("found".into()),
                    is_error: false,
                },
                MessagePart::Text {
                    text: "after".into()
                },
            ]
        );
    }

    #[test]
    fn preserves_multiple_reasoning_and_text_segments() {
        let mut record = RunRecord::default();
        for event in [
            StreamEvent::ReasoningDelta {
                text: "first".into(),
            },
            StreamEvent::ReasoningDelta {
                text: " thought".into(),
            },
            StreamEvent::ReasoningDone,
            StreamEvent::ReasoningDelta {
                text: "second".into(),
            },
            StreamEvent::TextDelta {
                text: "answer ".into(),
            },
            StreamEvent::ReasoningDelta {
                text: "third".into(),
            },
            StreamEvent::TextDelta {
                text: "done".into(),
            },
        ] {
            record.push(&event);
        }

        assert_eq!(
            record.parts,
            vec![
                MessagePart::Reasoning {
                    text: "first thought".into()
                },
                MessagePart::Reasoning {
                    text: "second".into()
                },
                MessagePart::Text {
                    text: "answer ".into()
                },
                MessagePart::Reasoning {
                    text: "third".into()
                },
                MessagePart::Text {
                    text: "done".into()
                },
            ]
        );
    }
}
