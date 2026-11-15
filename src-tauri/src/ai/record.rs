//! Accumulates streamed events into the final assistant message.

use serde::Serialize;

use super::StreamEvent;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ToolPart {
    id: String,
    name: String,
    arguments: String,
    result: Option<String>,
    is_error: bool,
}

/// What the assistant produced during one run.
#[derive(Debug, Default)]
pub struct RunRecord {
    pub text: String,
    pub reasoning: String,
    tools: Vec<ToolPart>,
}

impl RunRecord {
    /// Folds one forwarded event into the record.
    pub fn push(&mut self, event: &StreamEvent) {
        match event {
            StreamEvent::TextDelta { text } => self.text.push_str(text),
            StreamEvent::ReasoningDelta { text } => self.reasoning.push_str(text),
            StreamEvent::ToolCall { id, name, arguments } => self.tools.push(ToolPart {
                id: id.clone(),
                name: name.clone(),
                arguments: arguments.clone(),
                result: None,
                is_error: false,
            }),
            StreamEvent::ToolResult { id, result, is_error } => {
                if let Some(t) = self.tools.iter_mut().find(|t| &t.id == id) {
                    t.result = Some(result.clone());
                    t.is_error = *is_error;
                }
            }
            _ => {}
        }
    }

    pub fn reasoning(&self) -> Option<String> {
        (!self.reasoning.is_empty()).then(|| self.reasoning.clone())
    }

    /// JSON array of tool parts, or `None` when no tools were used.
    pub fn tool_calls_json(&self) -> Option<String> {
        (!self.tools.is_empty()).then(|| serde_json::to_string(&self.tools).unwrap_or_default())
    }
}
