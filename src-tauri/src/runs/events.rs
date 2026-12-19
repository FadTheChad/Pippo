use crate::ai::projects::ProjectChange;
use serde::Serialize;
use specta::Type;

/// A single chunk streamed from the AI backend to the frontend.
#[derive(Debug, Clone, Serialize, Type)]
#[serde(tag = "event", rename_all = "camelCase")]
pub enum StreamEvent {
    /// The request is now visible to `cancel_message`, before any provider work.
    Registered,
    TextDelta {
        text: String,
    },
    ReasoningDelta {
        text: String,
    },
    ReasoningDone,
    /// Provider counts for one completed request, never summed across tool calls.
    Usage {
        input: Option<u32>,
        output: Option<u32>,
        limit: Option<u32>,
    },
    /// A project proposal awaiting the user's decision during this run.
    ProjectReview {
        change: ProjectChange,
    },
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
    fn registration_is_a_chat_control_event() {
        assert_eq!(
            to_value(StreamEvent::Registered).unwrap(),
            json!({"event": "registered"})
        );
    }

    #[test]
    fn project_review_has_a_revision_scoped_payload() {
        let event = StreamEvent::ProjectReview {
            change: ProjectChange {
                path: "src/lib.rs".into(),
                before: Some("old".into()),
                after: "new".into(),
                revision: "rev-1".into(),
            },
        };
        assert_eq!(
            to_value(event).unwrap(),
            json!({
                "event": "projectReview",
                "change": {
                    "path": "src/lib.rs",
                    "before": "old",
                    "after": "new",
                    "revision": "rev-1"
                }
            })
        );
    }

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
