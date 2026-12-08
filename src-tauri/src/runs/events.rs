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
    #[serde(untagged)]
    Finished(FinalEvent),
}

/// Terminal event shared by both IPC channels, without an extra wire tag.
#[derive(Debug, Clone, Serialize, Type)]
#[serde(tag = "event", rename_all = "camelCase")]
pub enum FinalEvent {
    /// The run finished normally.
    Done,
    /// The run was stopped by the user.
    Cancelled,
    /// `kind` mirrors `AppError`'s serialized `kind` (e.g. `notConfigured`).
    Error { kind: String, message: String },
}

impl From<FinalEvent> for StreamEvent {
    fn from(event: FinalEvent) -> Self {
        Self::Finished(event)
    }
}

#[derive(Debug, Clone, Serialize, Type)]
#[serde(tag = "event", rename_all = "camelCase")]
pub enum NoteEvent {
    #[serde(rename_all = "camelCase")]
    Started {
        note_id: String,
        title: String,
    },
    /// `index` is zero-based.
    #[serde(rename_all = "camelCase")]
    SectionStarted {
        section_id: String,
        title: String,
        index: u32,
        total: u32,
    },
    TextDelta {
        text: String,
    },
    ReasoningDelta {
        text: String,
    },
    #[serde(untagged)]
    Finished(FinalEvent),
}

impl From<FinalEvent> for NoteEvent {
    fn from(event: FinalEvent) -> Self {
        Self::Finished(event)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, to_value};

    #[test]
    fn terminal_events_keep_the_same_flat_wire_shape_on_both_channels() {
        for (event, wire) in [
            (FinalEvent::Done, json!({"event": "done"})),
            (FinalEvent::Cancelled, json!({"event": "cancelled"})),
            (
                FinalEvent::Error {
                    kind: "provider".into(),
                    message: "offline".into(),
                },
                json!({"event": "error", "kind": "provider", "message": "offline"}),
            ),
        ] {
            assert_eq!(to_value(StreamEvent::from(event.clone())).unwrap(), wire);
            assert_eq!(to_value(NoteEvent::from(event)).unwrap(), wire);
        }
    }
}
