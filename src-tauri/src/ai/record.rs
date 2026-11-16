//! Accumulates streamed events into the final assistant message.

use serde::{Deserialize, Serialize};

use super::StreamEvent;

const ORDERED_PARTS_VERSION: u8 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolPart {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub arguments: String,
    #[serde(default)]
    pub result: Option<String>,
    #[serde(default)]
    pub is_error: bool,
}

/// One persisted assistant part, in the order in which it was streamed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum StoredPart {
    Text { text: String },
    Reasoning { text: String },
    Tool(ToolPart),
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OrderedPartsEnvelope {
    version: u8,
    parts: Vec<StoredPart>,
}

/// What the assistant produced during one run.
#[derive(Debug, Default)]
pub struct RunRecord {
    /// Aggregate text retained in the legacy `content` column.
    pub text: String,
    /// Aggregate reasoning retained in the legacy `reasoning` column.
    pub reasoning: String,
    parts: Vec<StoredPart>,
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
                self.text.push_str(text);
                if let Some(StoredPart::Text { text: part }) = self.parts.last_mut() {
                    part.push_str(text);
                } else {
                    self.parts.push(StoredPart::Text { text: text.clone() });
                }
            }
            StreamEvent::ReasoningDelta { text } => {
                if text.is_empty() {
                    return;
                }
                self.reasoning.push_str(text);
                if self.reasoning_open {
                    if let Some(StoredPart::Reasoning { text: part }) = self.parts.last_mut() {
                        part.push_str(text);
                        return;
                    }
                }
                self.parts
                    .push(StoredPart::Reasoning { text: text.clone() });
                self.reasoning_open = true;
            }
            StreamEvent::ReasoningDone => self.reasoning_open = false,
            StreamEvent::ToolCall {
                id,
                name,
                arguments,
            } => {
                self.reasoning_open = false;
                self.parts.push(StoredPart::Tool(ToolPart {
                    id: id.clone(),
                    name: name.clone(),
                    arguments: arguments.clone(),
                    result: None,
                    is_error: false,
                }));
            }
            StreamEvent::ToolResult {
                id,
                result,
                is_error,
            } => {
                if let Some(tool) = self.parts.iter_mut().rev().find_map(|part| match part {
                    StoredPart::Tool(tool) if &tool.id == id => Some(tool),
                    _ => None,
                }) {
                    tool.result = Some(result.clone());
                    tool.is_error = *is_error;
                }
            }
            _ => {}
        }
    }

    pub fn reasoning(&self) -> Option<String> {
        (!self.reasoning.is_empty()).then(|| self.reasoning.clone())
    }

    /// Current ordered-parts envelope for the existing `tool_calls` column.
    ///
    /// This is present for text/reasoning-only runs too, since their segment
    /// ordering cannot otherwise be represented by the legacy columns.
    pub fn tool_calls_json(&self) -> Option<String> {
        if self.parts.is_empty() {
            return None;
        }
        serde_json::to_string(&OrderedPartsEnvelope {
            version: ORDERED_PARTS_VERSION,
            parts: self.parts.clone(),
        })
        .ok()
    }
}

/// Decodes persisted assistant parts, preferring the current ordered envelope.
///
/// Legacy payloads contained only a JSON tool array, with text and reasoning in
/// their own columns. Malformed payloads also fall back to those columns.
pub fn stored_parts(
    content: &str,
    reasoning: Option<&str>,
    tool_calls: Option<&str>,
) -> Vec<StoredPart> {
    if let Some(parts) = tool_calls.and_then(ordered_parts) {
        return parts;
    }

    let mut parts = Vec::new();
    if let Some(text) = reasoning.filter(|text| !text.is_empty()) {
        parts.push(StoredPart::Reasoning {
            text: text.to_string(),
        });
    }
    if let Some(calls) = tool_calls.and_then(legacy_tool_parts) {
        parts.extend(calls.into_iter().map(StoredPart::Tool));
    }
    if !content.is_empty() {
        parts.push(StoredPart::Text {
            text: content.to_string(),
        });
    }
    parts
}

fn ordered_parts(raw: &str) -> Option<Vec<StoredPart>> {
    let envelope: OrderedPartsEnvelope = serde_json::from_str(raw).ok()?;
    (envelope.version == ORDERED_PARTS_VERSION).then_some(envelope.parts)
}

fn legacy_tool_parts(raw: &str) -> Option<Vec<ToolPart>> {
    serde_json::from_str(raw).ok()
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

        let raw = record.tool_calls_json().expect("ordered payload");
        let parts = stored_parts("duplicate", Some("duplicate"), Some(&raw));
        assert_eq!(
            parts,
            vec![
                StoredPart::Text {
                    text: "before".into()
                },
                StoredPart::Tool(ToolPart {
                    id: "t1".into(),
                    name: "lookup".into(),
                    arguments: r#"{"query":"x"}"#.into(),
                    result: Some("found".into()),
                    is_error: false,
                }),
                StoredPart::Text {
                    text: "after".into()
                },
            ]
        );
        assert_eq!(record.text, "beforeafter");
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

        let raw = record.tool_calls_json().expect("ordered payload");
        let parts = stored_parts("duplicate", Some("duplicate"), Some(&raw));
        assert_eq!(
            parts,
            vec![
                StoredPart::Reasoning {
                    text: "first thought".into()
                },
                StoredPart::Reasoning {
                    text: "second".into()
                },
                StoredPart::Text {
                    text: "answer ".into()
                },
                StoredPart::Reasoning {
                    text: "third".into()
                },
                StoredPart::Text {
                    text: "done".into()
                },
            ]
        );
        assert_eq!(record.reasoning, "first thoughtsecondthird");
        assert_eq!(record.text, "answer done");
    }

    #[test]
    fn decodes_legacy_tool_array_with_legacy_columns() {
        let raw = r#"[{"id":"t1","name":"lookup","arguments":"{}","result":"ok","isError":false}]"#;
        let parts = stored_parts("answer", Some("thinking"), Some(raw));
        assert_eq!(
            parts,
            vec![
                StoredPart::Reasoning {
                    text: "thinking".into()
                },
                StoredPart::Tool(ToolPart {
                    id: "t1".into(),
                    name: "lookup".into(),
                    arguments: "{}".into(),
                    result: Some("ok".into()),
                    is_error: false,
                }),
                StoredPart::Text {
                    text: "answer".into()
                },
            ]
        );
    }

    #[test]
    fn malformed_ordered_payload_falls_back_to_legacy_columns() {
        let parts = stored_parts(
            "answer",
            Some("thinking"),
            Some(r#"{"version":1,"parts":"broken"}"#),
        );
        assert_eq!(
            parts,
            vec![
                StoredPart::Reasoning {
                    text: "thinking".into()
                },
                StoredPart::Text {
                    text: "answer".into()
                },
            ]
        );
    }
}
