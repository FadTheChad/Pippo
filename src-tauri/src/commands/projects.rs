pub(super) use crate::ai::projects::BOOKMARKS;
use crate::ai::projects::{commit_change, ProjectAccess, ProjectInfo, Projects};
use crate::db::repo;
use crate::error::{AppError, AppResult};
use std::path::PathBuf;
use tauri::State;
use tauri_plugin_dialog::DialogExt;
use toasty::Db;

// The webview can request a picker, never supply an arbitrary filesystem root.
#[tauri::command]
#[specta::specta]
pub async fn attach_project(
    context: String,
    app: tauri::AppHandle,
    db: State<'_, Db>,
    projects: State<'_, Projects>,
) -> AppResult<Option<ProjectInfo>> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .set_title("Choose a folder for this chat")
        .pick_folder(move |path| {
            let _ = tx.send(path);
        });
    let Some(selected) = rx.await.map_err(|_| AppError::ChannelClosed)? else {
        return Ok(None);
    };
    let root = selected
        .into_path()
        .map_err(|e| AppError::Io(e.to_string()))?;
    attach_selected(&db, &projects, root, &context)
        .await
        .map(Some)
}

async fn attach_selected(
    db: &Db,
    projects: &Projects,
    root: PathBuf,
    context: &str,
) -> AppResult<ProjectInfo> {
    let _guard = BOOKMARKS.lock().await;
    let previous = projects.current(context);
    let registry = projects.clone();
    let key = context.to_owned();
    let info = tokio::task::spawn_blocking(move || registry.attach(root, &key))
        .await
        .map_err(|e| AppError::Io(e.to_string()))??;
    if !context.starts_with("new:") {
        if let Err(error) = save(db, projects, &info.id, context, None).await {
            projects.disconnect(&info.id);
            return Err(error);
        }
        // Revoke the old grant here, not when the webview eventually receives
        // the new id. A delayed disconnect of the old id is now a no-op.
        if let Some(previous) = previous {
            projects.disconnect(&previous.id);
        }
    }
    Ok(info)
}

async fn save(
    db: &Db,
    projects: &Projects,
    id: &str,
    owner: &str,
    permissions: Option<ProjectAccess>,
) -> AppResult<()> {
    let bookmark = projects.bookmark(id, permissions)?;
    repo::save_project(db, owner, &bookmark).await
}

#[tauri::command]
#[specta::specta]
pub async fn promote_project(
    id: String,
    conversation_id: String,
    db: State<'_, Db>,
    projects: State<'_, Projects>,
) -> AppResult<()> {
    promote(&db, &projects, &id, &conversation_id).await
}

async fn promote(db: &Db, projects: &Projects, id: &str, owner: &str) -> AppResult<()> {
    let _guard = BOOKMARKS.lock().await;
    if projects.owner(id).is_some() || repo::saved_project(db, owner).await?.is_some() {
        return Err(AppError::Invalid(
            "This project is already attached to a chat.".into(),
        ));
    }
    save(db, projects, id, owner, None).await?;
    projects.promote(id, owner)
}

#[tauri::command]
#[specta::specta]
pub async fn restore_project(
    conversation_id: String,
    db: State<'_, Db>,
    projects: State<'_, Projects>,
) -> AppResult<Option<ProjectInfo>> {
    restore(&db, &projects, &conversation_id).await
}

async fn restore(db: &Db, projects: &Projects, owner: &str) -> AppResult<Option<ProjectInfo>> {
    let _guard = BOOKMARKS.lock().await;
    if let Some(current) = projects.current(owner) {
        return Ok(Some(current));
    }
    let Some(saved) = repo::saved_project(db, owner).await? else {
        return Ok(None);
    };
    let registry = projects.clone();
    let owner = owner.to_owned();
    tokio::task::spawn_blocking(move || registry.reopen(&saved, owner))
        .await
        .map_err(|e| AppError::Io(e.to_string()))?
        .map(Some)
}

#[tauri::command]
#[specta::specta]
pub async fn forget_saved_project(
    conversation_id: String,
    db: State<'_, Db>,
    projects: State<'_, Projects>,
) -> AppResult<()> {
    forget(&db, &projects, &conversation_id).await
}

async fn forget(db: &Db, projects: &Projects, owner: &str) -> AppResult<()> {
    let _guard = BOOKMARKS.lock().await;
    repo::forget_saved_project(db, owner).await?;
    projects.forget(owner);
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn project_access(
    id: String,
    permissions: ProjectAccess,
    db: State<'_, Db>,
    projects: State<'_, Projects>,
) -> AppResult<ProjectInfo> {
    access(&db, &projects, &id, permissions).await
}

async fn access(
    db: &Db,
    projects: &Projects,
    id: &str,
    permissions: ProjectAccess,
) -> AppResult<ProjectInfo> {
    let _guard = BOOKMARKS.lock().await;
    if let Some(owner) = projects.owner(id) {
        save(db, projects, id, &owner, Some(permissions)).await?;
    }
    projects.access(id, permissions)
}

#[tauri::command]
#[specta::specta]
pub async fn disconnect_project(
    id: String,
    db: State<'_, Db>,
    projects: State<'_, Projects>,
) -> AppResult<()> {
    disconnect(&db, &projects, &id).await
}

async fn disconnect(db: &Db, projects: &Projects, id: &str) -> AppResult<()> {
    let _guard = BOOKMARKS.lock().await;
    if let Some(owner) = projects.owner(id) {
        repo::forget_saved_project(db, &owner).await?;
    }
    projects.disconnect(id);
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn resolve_project_change(
    id: String,
    revision: String,
    apply: bool,
    projects: State<'_, Projects>,
    db: State<'_, Db>,
) -> AppResult<()> {
    resolve(&db, projects.inner().clone(), id, revision, apply).await
}

async fn resolve(
    db: &Db,
    projects: Projects,
    id: String,
    revision: String,
    apply: bool,
) -> AppResult<()> {
    commit_change(db, move || projects.resolve(&id, &revision, apply)).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runs::CancelFlag;
    use std::fs;

    async fn chat() -> (Db, String) {
        let db = crate::db::open_url("sqlite::memory:").await.unwrap();
        let id = repo::create_conversation(&db).await.unwrap().id;
        (db, id)
    }

    #[tokio::test]
    async fn approved_replacement_survives_cancel_before_rig_returns_and_is_not_archived_twice() {
        use crate::db::models::{MessagePart, MessageRole};
        use serde_json::Value;
        for previous in [false, true] {
            let (db, owner) = chat().await;
            let text = |s: &str| MessagePart::Text { text: s.into() };
            repo::add_message(
                &db,
                "user".into(),
                &owner,
                MessageRole::User,
                vec![text("original")],
            )
            .await
            .unwrap();
            if previous {
                repo::add_message(
                    &db,
                    "answer".into(),
                    &owner,
                    MessageRole::Assistant,
                    vec![text("existing answer")],
                )
                .await
                .unwrap();
            }
            let projects = Projects::default();
            let dir = tempfile::tempdir().unwrap();
            let file = dir.path().join("note");
            let side = "same\r\n".repeat(5);
            fs::write(&file, format!("{side}before\r\n{side}")).unwrap();
            let id = projects.attach(dir.path().into(), &owner).unwrap().id;
            projects
                .access(
                    &id,
                    ProjectAccess {
                        writable: true,
                        auto_apply: false,
                    },
                )
                .unwrap();
            let cancel = CancelFlag::default();
            let grant = projects.grant(&id, &owner, cancel.clone()).unwrap();
            grant.read("note").unwrap();
            let after = format!("{side}écrit\r\n{side}");
            let change = grant.propose("note", after.clone()).unwrap();
            let revision = change.revision.clone();
            let (sent, received) = tokio::sync::oneshot::channel();
            let mut waiting = Box::pin(grant.review(change, None, |change| {
                sent.send(change.revision).unwrap();
                Ok(())
            }));
            tokio::select! {
                _ = &mut waiting => panic!("review ended before approval"),
                ready = received => assert_eq!(ready.unwrap(),revision),
            }
            resolve(&db, projects, id, revision.clone(), true)
                .await
                .unwrap();
            // Cancel without allowing the tool future to read its decision.
            cancel.cancel();
            drop(waiting);
            assert_eq!(fs::read_to_string(file).unwrap(), after);
            let stored = repo::list_messages(&db, &owner).await.unwrap();
            assert_eq!(stored.len(), 2);
            assert_eq!(stored[0].parts.0, [text("original")]);
            if previous {
                assert_eq!(stored[1].parts[0], text("existing answer"));
            }
            let receipt = stored[1].parts.last().unwrap();
            let MessagePart::Tool {
                id: receipt_id,
                name,
                arguments,
                result: Some(result),
                ..
            } = receipt
            else {
                panic!()
            };
            assert_ne!(receipt_id, &revision);
            assert_eq!(name, "project_write");
            assert!(!arguments.contains("content"));
            let result: Value = serde_json::from_str(result).unwrap();
            let kept = "same\r\n".repeat(3);
            assert_eq!(result["context"]["startLine"], 3);
            assert_eq!(
                result["context"]["before"],
                format!("{kept}before\r\n{kept}")
            );
            assert_eq!(result["context"]["after"], format!("{kept}écrit\r\n{kept}"));

            // Simulate finalization with the ordered transcript, first rolling
            // back on a duplicate reply ID, then committing successfully.
            let mut projected = receipt.clone();
            if let MessagePart::Tool { id, .. } = &mut projected {
                *id = "provider-call".into();
            }
            let ordered = vec![projected, text("done")];
            assert!(repo::commit_reviewed_reply(
                &db,
                &owner,
                "user",
                "updated".into(),
                "user".into(),
                ordered.clone(),
                vec![receipt_id.clone()]
            )
            .await
            .is_err());
            let rolled_back = repo::list_messages(&db, &owner).await.unwrap();
            assert_eq!(rolled_back[0].parts.0, stored[0].parts.0);
            assert_eq!(rolled_back[1].parts.0, stored[1].parts.0);
            repo::commit_reviewed_reply(
                &db,
                &owner,
                "user",
                "updated".into(),
                "new".into(),
                ordered.clone(),
                vec![receipt_id.clone()],
            )
            .await
            .unwrap();
            let messages = repo::list_messages(&db, &owner).await.unwrap();
            assert_eq!(messages.len(), 2);
            assert_eq!(messages[1].parts.0, ordered);
            let variants = repo::reply_variants(&db, &owner, "user").await.unwrap();
            if previous {
                assert_eq!(variants.len(), 1);
                assert_eq!(variants[0].0, "answer");
                repo::restore_variant(&db, &owner, "user", "answer")
                    .await
                    .unwrap();
                assert_eq!(
                    repo::list_messages(&db, &owner).await.unwrap()[1].parts.0,
                    [text("existing answer")]
                );
            } else {
                assert!(variants.is_empty());
            }
        }
    }

    #[tokio::test]
    async fn auto_apply_preference_survives_promotion_and_does_not_approve_pending_reviews() {
        let (db, owner) = chat().await;
        let dir = tempfile::tempdir().unwrap();
        let projects = Projects::default();
        let info = attach_selected(&db, &projects, dir.path().into(), "new:chat")
            .await
            .unwrap();
        access(
            &db,
            &projects,
            &info.id,
            ProjectAccess {
                writable: true,
                auto_apply: true,
            },
        )
        .await
        .unwrap();
        promote(&db, &projects, &info.id, &owner).await.unwrap();
        let projects = Projects::default();
        let restored = restore(&db, &projects, &owner).await.unwrap().unwrap();
        assert!(restored.access.auto_apply && restored.access.writable);
        access(
            &db,
            &projects,
            &restored.id,
            ProjectAccess {
                writable: true,
                auto_apply: false,
            },
        )
        .await
        .unwrap();
        let projects = Projects::default();
        let saved = restore(&db, &projects, &owner).await.unwrap().unwrap();
        assert!(saved.access.writable && !saved.access.auto_apply);
        let grant = projects
            .grant(&saved.id, &owner, CancelFlag::default())
            .unwrap();
        let change = grant.propose("new.txt", "never".into()).unwrap();
        let rev = change.revision.clone();
        let (tx, rx) = tokio::sync::oneshot::channel();
        let mut wait = Box::pin(grant.review(change, None, |_| {
            tx.send(()).unwrap();
            Ok(())
        }));
        tokio::select! { _=&mut wait=>panic!("unexpected approval"), _=rx=>{} }
        access(
            &db,
            &projects,
            &saved.id,
            ProjectAccess {
                writable: true,
                auto_apply: true,
            },
        )
        .await
        .unwrap();
        assert_eq!(wait.await.unwrap().status(), "conflict");
        assert!(projects.resolve(&saved.id, &rev, true).is_err());
        assert!(!dir.path().join("new.txt").exists());
    }

    #[tokio::test]
    async fn restores_only_the_selected_folder_with_a_fresh_scoped_handle() {
        let (db, owner) = chat().await;
        let dir = tempfile::tempdir().unwrap();
        let projects = Projects::default();
        let path = dir.path().to_str().unwrap();
        assert!(restore(&db, &projects, path).await.unwrap().is_none());
        assert!(promote(&db, &projects, path, &owner).await.is_err());
        assert!(access(
            &db,
            &projects,
            path,
            ProjectAccess {
                writable: true,
                auto_apply: false
            }
        )
        .await
        .is_err());
        assert!(restore(&db, &projects, &owner).await.unwrap().is_none());

        let info = attach_selected(&db, &projects, dir.path().into(), &owner)
            .await
            .unwrap();
        access(
            &db,
            &projects,
            &info.id,
            ProjectAccess {
                writable: true,
                auto_apply: false,
            },
        )
        .await
        .unwrap();
        drop(projects);
        fs::write(dir.path().join("note"), "selected").unwrap();
        let projects = Projects::default();
        let restored = restore(&db, &projects, &owner).await.unwrap().unwrap();
        assert_ne!(restored.id, info.id);
        assert_eq!(restored.root, path);
        assert!(restored.access.writable);
        assert_eq!(
            restore(&db, &projects, &owner).await.unwrap().unwrap().id,
            restored.id
        );
        assert!(projects
            .grant(&restored.id, "other", CancelFlag::default())
            .is_err());
        let grant = projects
            .grant(&restored.id, &owner, CancelFlag::default())
            .unwrap();
        assert_eq!(grant.read("note").unwrap(), "selected");
        disconnect(&db, &projects, &restored.id).await.unwrap();
        assert!(grant.read("note").is_err());
        assert!(restore(&db, &Projects::default(), &owner)
            .await
            .unwrap()
            .is_none());
    }

    #[tokio::test]
    async fn missing_or_replaced_folder_stays_saved_until_explicitly_forgotten() {
        let (db, owner) = chat().await;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("selected");
        let moved = dir.path().join("moved");
        fs::create_dir(&root).unwrap();
        attach_selected(&db, &Projects::default(), root.clone(), &owner)
            .await
            .unwrap();
        let projects = Projects::default();
        fs::rename(&root, &moved).unwrap();
        assert!(restore(&db, &projects, &owner).await.is_err());
        fs::create_dir(&root).unwrap();
        assert!(restore(&db, &projects, &owner).await.is_err());
        assert!(projects.current(&owner).is_none());
        fs::remove_dir(&root).unwrap();
        fs::rename(&moved, &root).unwrap();
        assert!(restore(&db, &Projects::default(), &owner)
            .await
            .unwrap()
            .is_some());
        fs::rename(&root, &moved).unwrap();
        forget(&db, &projects, &owner).await.unwrap();
        assert!(restore(&db, &projects, &owner).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn replacing_then_disconnecting_old_handle_keeps_new_selection() {
        let (db, owner) = chat().await;
        let projects = Projects::default();
        let first = tempfile::tempdir().unwrap();
        let second = tempfile::tempdir().unwrap();
        let old = attach_selected(&db, &projects, first.path().into(), &owner)
            .await
            .unwrap();
        let new = attach_selected(&db, &projects, second.path().into(), &owner)
            .await
            .unwrap();
        assert!(access(
            &db,
            &projects,
            &old.id,
            ProjectAccess {
                writable: true,
                auto_apply: false
            }
        )
        .await
        .is_err());
        disconnect(&db, &projects, &old.id).await.unwrap();
        let saved = restore(&db, &Projects::default(), &owner)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(saved.root, new.root);
        assert!(!saved.access.writable);
    }

    #[tokio::test]
    async fn draft_survives_failed_creation_or_submission_but_not_a_used_chat_deletion() {
        let (db, owner) = chat().await;
        let projects = Projects::default();
        let dir = tempfile::tempdir().unwrap();
        let draft = attach_selected(&db, &projects, dir.path().into(), "new:d")
            .await
            .unwrap();
        access(
            &db,
            &projects,
            &draft.id,
            ProjectAccess {
                writable: true,
                auto_apply: false,
            },
        )
        .await
        .unwrap();
        assert!(repo::saved_project(&db, "new:d").await.unwrap().is_none());
        assert!(promote(&db, &projects, &draft.id, "absent").await.is_err());
        assert!(projects
            .grant(&draft.id, &owner, CancelFlag::default())
            .is_err());
        promote(&db, &projects, &draft.id, &owner).await.unwrap();
        let retry = repo::create_conversation(&db).await.unwrap().id;
        assert!(promote(&db, &projects, &draft.id, &retry).await.is_err());
        repo::delete_conversation(&db, &owner).await.unwrap();
        projects.deleted(&owner);
        promote(&db, &projects, &draft.id, &retry).await.unwrap();
        assert!(
            restore(&db, &Projects::default(), &retry)
                .await
                .unwrap()
                .unwrap()
                .access
                .writable
        );
        let grant = projects
            .grant(&draft.id, &retry, CancelFlag::default())
            .unwrap();
        repo::delete_conversation(&db, &retry).await.unwrap();
        projects.deleted(&retry);
        assert!(grant.list("").is_err());
        assert!(projects
            .access(
                &draft.id,
                ProjectAccess {
                    writable: true,
                    auto_apply: false
                }
            )
            .is_err());
    }
}
