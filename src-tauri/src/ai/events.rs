use serde::Serialize;
use specta::Type;

/// A single chunk streamed from the AI backend to the frontend.
#[derive(Debug, Clone, Serialize, Type)]
#[serde(tag = "event", rename_all = "camelCase")]
pub enum StreamEvent {
    TextDelta {
        text: String,
    },
    ReasoningDelta {
        text: String,
    },
    ReasoningDone,
    ToolCallStart {
        id: String,
        name: String,
        arguments: String,
    },
    ToolCallDelta {
        id: String,
        delta: String,
    },
    ToolResult {
        id: String,
        result: String,
    },
    Done,
    Error {
        message: String,
    },
}
