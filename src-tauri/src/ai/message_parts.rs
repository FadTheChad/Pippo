//! Accumulates streamed events into the final assistant message.

use crate::db::models::MessagePart;
use crate::runs::StreamEvent;
use serde_json::{json, Value};
use std::collections::HashMap;

/// What the assistant produced during one run.
#[derive(Debug, Default)]
pub struct RunRecord {
    pub parts: Vec<MessagePart>,
    // Locally minted receipt IDs, never provider call IDs. These are the
    // provisional receipts superseded by this ordered run on commit.
    pub(crate) applied: Vec<String>,
    reasoning_open: bool,
    // Never serialize unreviewed input, including on interruption.
    project_inputs: HashMap<String, String>,
}

impl RunRecord {
    pub(super) fn recover_applied(&mut self, path: &str, receipt: MessagePart) {
        let MessagePart::Tool {
            id: revision,
            name: tool,
            ..
        } = &receipt
        else {
            unreachable!()
        };
        self.applied.push(revision.clone());
        // Rig emits all calls before the ordered results. Keep the original
        // slot even when an earlier, still-pending sibling held this result up.
        for part in &mut self.parts {
            let MessagePart::Tool {
                id,
                name,
                result: None,
                ..
            } = part
            else {
                continue;
            };
            if name == tool
                && self
                    .project_inputs
                    .get(id)
                    .and_then(|input| serde_json::from_str::<Value>(input).ok())
                    .is_some_and(|input| input["path"] == path)
            {
                self.project_inputs.remove(id);
                *part = receipt;
                return;
            }
        }
        self.parts.push(receipt);
    }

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
                    arguments: if name.starts_with("project_") {
                        self.project_inputs.insert(id.clone(), arguments.clone());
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
                    arguments,
                    ..
                }) = self.parts.iter_mut().rev().find(
                    |part| matches!(part, MessagePart::Tool { id: call_id, .. } if call_id == id),
                ) {
                    *stored = if name.starts_with("project_") {
                        let input = self.project_inputs.remove(id);
                        let details = input
                            .as_deref()
                            .and_then(|input| project_details(name, input, result, *is_error));
                        if let Some((saved, output)) = details {
                            *arguments = saved;
                            Some(output)
                        } else {
                            safe_project_result(name, result, *is_error)
                        }
                    } else {
                        Some(result.clone())
                    };
                    *failed = *is_error;
                }
            }
            _ => {}
        }
    }
}

// Keep only declared parameters and the budgeted page that Rig returned. For
// proposals, include code only on approval. This transcript is not model history.
fn project_details(
    name: &str,
    arguments: &str,
    result: &str,
    is_error: bool,
) -> Option<(String, String)> {
    if is_error {
        return None;
    }
    let mut input: Value = serde_json::from_str(arguments).ok()?;
    let mut receipt: Value = serde_json::from_str(result).ok()?;
    let parameters: &[&str] = match name {
        "project_read" if receipt["text"].is_string() => {
            &["path", "offset", "limit", "startLine", "endLine"]
        }
        "project_list" if receipt["entries"].is_array() => &["dir", "offset"],
        "project_glob" if receipt["entries"].is_array() => &["pattern", "dir", "offset"],
        "project_search" if receipt["matches"].is_array() => &["path", "query", "offset"],
        "project_grep" if receipt["matches"].is_array() => &[
            "query",
            "dir",
            "pattern",
            "offset",
            "regex",
            "caseSensitive",
            "context",
        ],
        "project_edit" | "project_write" => &[],
        _ => return None,
    };
    if !parameters.is_empty() {
        input
            .as_object_mut()?
            .retain(|key, _| parameters.contains(&key.as_str()));
        return Some((input.to_string(), result.to_owned()));
    }
    let path = receipt["path"].as_str()?;
    if input["path"].as_str()? != path {
        return None;
    }
    let status = receipt["status"].as_str()?;
    let applied = receipt["applied"].as_bool()?;
    let saved = match (status, applied, name) {
        ("applied", true, "project_write") if receipt["created"] == true => {
            json!({"path":path,"content":input["content"].as_str()?})
        }
        ("applied", true, "project_edit" | "project_write") => {
            // The numbered context already holds the reviewed changes. Avoid
            // duplicating every replacement in the saved tool input.
            if !receipt["context"].is_object() {
                return None;
            }
            json!({"path":path})
        }
        ("declined" | "conflict", false, _) => json!({"path":path}),
        _ => return None,
    };
    let created = applied && name == "project_write" && receipt["created"] == true;
    let mut decision = json!({"path":path,"status":status,"applied":applied,"created":created});
    if applied && !created && receipt["context"].is_object() {
        decision["context"] = receipt["context"].take();
    }
    Some((saved.to_string(), decision.to_string()))
}

fn safe_project_result(name: &str, result: &str, is_error: bool) -> Option<String> {
    // Rig's own argument errors can echo file contents. Store only the safe
    // feedback supplied by our tools, never a raw failure payload.
    if is_error && result.starts_with(super::project_tools::ERROR_PREFIX) {
        return Some(result.to_owned());
    }
    if is_error || !matches!(name, "project_write" | "project_edit") {
        return None;
    }
    let value: Value = serde_json::from_str(result).ok()?;
    let status = value["status"].as_str();
    let applied = value["applied"].as_bool();
    match (status, applied) {
        (Some("applied"), Some(true)) | (Some("declined" | "conflict"), Some(false)) => {
            Some(json!({"status": status, "applied": applied}).to_string())
        }
        _ => None,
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

    #[tokio::test]
    async fn applied_code_survives_database_reopen_without_unapproved_content() {
        use crate::db::{models::MessageRole, repo};
        let dir = tempfile::tempdir().unwrap();
        let url = format!("sqlite://{}", dir.path().join("chat.db").display());
        let db = crate::db::open_url(&url).await.unwrap();
        let chat = repo::create_conversation(&db).await.unwrap();
        let mut record = RunRecord::default();
        let context =
            json!({"before":"<h1>Home</h1>\r\n","after":"<h1>Welcome</h1>\r\n","startLine":9});
        for (id, name, input, status) in [
            (
                "a",
                "project_write",
                json!({"content":"<h1>Home</h1>\n","extra":"secret"}),
                "applied",
            ),
            (
                "b",
                "project_edit",
                json!({"edits":[{"old":"Home","new":"Welcome"}]}),
                "applied",
            ),
            (
                "c",
                "project_edit",
                json!({"edits":[{"old":"Welcome","new":"secret"}]}),
                "declined",
            ),
            (
                "d",
                "project_write",
                json!({"content":"secret"}),
                "conflict",
            ),
        ] {
            let mut args = input;
            args["path"] = json!("index.html");
            record.push(&StreamEvent::ToolCall {
                id: id.into(),
                name: name.into(),
                arguments: args.to_string(),
            });
            let mut receipt = json!({"path":"index.html","status":status,"applied":status=="applied","created":id=="a"});
            receipt["context"] = if id == "b" {
                context.clone()
            } else {
                json!({"after":"secret"})
            };
            record.push(&StreamEvent::ToolResult {
                id: id.into(),
                is_error: false,
                result: receipt.to_string(),
            });
        }
        let pages = [
            (
                "project_read",
                json!({"path":"a","offset":4,"limit":3}),
                json!({"path":"a","offset":4,"startLine":2,"text":"a\r\n","nextOffset":7,"truncated":true}),
            ),
            (
                "project_read",
                json!({"path":"a","startLine":15,"endLine":16}),
                json!({"path":"a","startLine":15,"text":"one\ntwo\n","nextOffset":null,"truncated":false}),
            ),
            (
                "project_glob",
                json!({"dir":"src","pattern":"**/*.rs","offset":3}),
                json!({"dir":"src","pattern":"**/*.rs","entries":["src/a.rs"],"truncated":true,"nextOffset":4,"scanLimited":false}),
            ),
            (
                "project_grep",
                json!({"dir":"src","query":"fn .*","pattern":"*.rs","offset":1,"regex":true,"caseSensitive":false,"context":2}),
                json!({"dir":"src","query":"fn .*","pattern":"*.rs","matches":[{"path":"src/a.rs","line":3,"snippet":"fn a() {}","offset":10}],"truncated":true,"nextOffset":null,"scanLimited":true}),
            ),
            (
                "project_list",
                json!({"dir":"src/","offset":1}),
                json!({"dir":"src","entries":["src/a"],"nextOffset":null,"truncated":false}),
            ),
            (
                "project_search",
                json!({"path":"a","query":"abc","offset":2}),
                json!({"path":"a","matches":[{"offset":10,"line":3,"snippet":"abc"}],"nextOffset":null,"truncated":false}),
            ),
        ];
        for &(name, ref args, ref page) in &pages {
            let mut input = args.clone();
            input["extra"] = json!("secret");
            if matches!(name, "project_glob" | "project_grep") {
                input["path"] = json!("secret");
                input["startLine"] = json!(8);
            }
            if name == "project_glob" {
                input["query"] = json!("secret");
            }
            record.push(&StreamEvent::ToolCall {
                id: name.into(),
                name: name.into(),
                arguments: input.to_string(),
            });
            record.push(&StreamEvent::ToolResult {
                id: name.into(),
                is_error: false,
                result: page.to_string(),
            });
        }
        repo::add_message(
            &db,
            "answer".into(),
            &chat.id,
            MessageRole::Assistant,
            record.parts,
        )
        .await
        .unwrap();
        drop(db);
        let reopened = crate::db::open_url(&url).await.unwrap();
        let messages = repo::list_messages(&reopened, &chat.id).await.unwrap();
        let parts = &messages[0].parts.0;
        assert!(!serde_json::to_string(parts).unwrap().contains("secret"));
        let MessagePart::Tool {
            arguments,
            result: Some(result),
            ..
        } = &parts[0]
        else {
            panic!()
        };
        assert_eq!(
            serde_json::from_str::<Value>(arguments).unwrap()["content"],
            "<h1>Home</h1>\n"
        );
        assert_eq!(
            serde_json::from_str::<Value>(result).unwrap()["created"],
            true
        );
        let MessagePart::Tool {
            arguments,
            result: Some(result),
            ..
        } = &parts[1]
        else {
            panic!()
        };
        assert_eq!(
            serde_json::from_str::<Value>(result).unwrap()["context"],
            context
        );
        for (i, (_, args, page)) in pages.into_iter().enumerate() {
            let MessagePart::Tool {
                arguments,
                result: Some(result),
                ..
            } = &parts[4 + i]
            else {
                panic!()
            };
            assert_eq!(serde_json::from_str::<Value>(arguments).unwrap(), args);
            assert_eq!(result, &page.to_string());
        }
        assert_eq!(
            serde_json::from_str::<Value>(arguments).unwrap(),
            json!({"path":"index.html"})
        );
    }

    #[test]
    fn a_full_replacement_keeps_only_the_numbered_diff() {
        let receipt = json!({"status":"applied","applied":true,"created":false,"path":"a",
            "context":{"before":"initial\n","after":"changed\n","startLine":17}});
        let (input, saved) = project_details(
            "project_write",
            r#"{"path":"a","content":"entire file"}"#,
            &receipt.to_string(),
            false,
        )
        .unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&input).unwrap(),
            json!({"path":"a"})
        );
        assert_eq!(serde_json::from_str::<Value>(&saved).unwrap(), receipt);
    }

    #[test]
    fn project_decision_receipts_keep_only_the_safe_outcome() {
        for (status, applied) in [("applied", true), ("declined", false), ("conflict", false)] {
            let receipt = json!({"path":"private.txt", "status":status, "applied":applied,
                "before":"secret", "after":"private"})
            .to_string();
            let sanitized = safe_project_result("project_edit", &receipt, false).unwrap();
            assert_eq!(
                serde_json::from_str::<Value>(&sanitized).unwrap(),
                json!({"status": status, "applied": applied})
            );
            assert!(safe_project_result("project_read", &receipt, false).is_none());
            assert!(safe_project_result("project_edit", &receipt, true).is_none());
        }
        let inconsistent = r#"{"status":"applied","applied":false}"#;
        assert!(safe_project_result("project_write", inconsistent, false).is_none());
    }

    #[test]
    fn project_errors_keep_the_recovery_step_but_not_rejected_code() {
        let mut record = RunRecord::default();
        record.push(&StreamEvent::ToolCall {
            id: "e".into(),
            name: "project_edit".into(),
            arguments: json!({"path":"counter.html","old":"secret","new":"draft"}).to_string(),
        });
        let feedback = String::from("Project: The old text was not found. Use project_read.");
        record.push(&StreamEvent::ToolResult {
            id: "e".into(),
            result: feedback.clone(),
            is_error: true,
        });
        let MessagePart::Tool {
            arguments,
            result,
            is_error,
            ..
        } = &record.parts[0]
        else {
            panic!()
        };
        assert!(*is_error);
        assert_eq!(result.as_ref(), Some(&feedback));
        assert_eq!(arguments, "{}");
        assert!(safe_project_result("project_edit", "invalid JSON: secret", true).is_none());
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
