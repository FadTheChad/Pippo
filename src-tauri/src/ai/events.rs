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
    /// A tool call committed to history (arguments are a JSON string).
    ToolCall {
        id: String,
        name: String,
        arguments: String,
    },
    #[serde(rename_all = "camelCase")]
    ToolResult {
        id: String,
        result: String,
        is_error: bool,
    },
    /// The conversation was auto-titled from the first message.
    TitleUpdated {
        title: String,
    },
    /// The run finished normally.
    Done,
    /// The run was stopped by the user.
    Cancelled,
    /// `kind` mirrors `AppError`'s serialized `kind` (e.g. `notConfigured`).
    Error {
        kind: String,
        message: String,
    },
}
