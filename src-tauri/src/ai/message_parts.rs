//! Accumulates streamed events into the final assistant message.

use crate::db::models::MessagePart;
use crate::runs::StreamEvent;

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
                    arguments: arguments.clone(),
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
                    ..
                }) = self.parts.iter_mut().rev().find(
                    |part| matches!(part, MessagePart::Tool { id: call_id, .. } if call_id == id),
                ) {
                    *stored = Some(result.clone());
                    *failed = *is_error;
                }
            }
            _ => {}
        }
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
