use crate::ai::projects::{ProjectInfo, Projects};
use crate::db::repo;
use crate::error::{AppError, AppResult};
use std::path::PathBuf;
use tauri::State;
use tauri_plugin_dialog::DialogExt;
use toasty::Db;

// Serialize durable changes with capability publication/revocation, including
// chat deletion. Never hold this while waiting for the user or a model turn.
pub(super) static BOOKMARKS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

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
        if let Err(error) = save(db, projects, &info.id, context, Some(false)).await {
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
    writable: Option<bool>,
) -> AppResult<()> {
    let bookmark = projects.bookmark(id, writable)?;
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
    writable: bool,
    db: State<'_, Db>,
    projects: State<'_, Projects>,
) -> AppResult<ProjectInfo> {
    access(&db, &projects, &id, writable).await
}

async fn access(db: &Db, projects: &Projects, id: &str, writable: bool) -> AppResult<ProjectInfo> {
    let _guard = BOOKMARKS.lock().await;
    if let Some(owner) = projects.owner(id) {
        save(db, projects, id, &owner, Some(writable)).await?;
    }
    projects.access(id, writable)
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
) -> AppResult<()> {
    let projects = projects.inner().clone();
    tokio::task::spawn_blocking(move || projects.resolve(&id, &revision, apply))
        .await
        .map_err(|e| AppError::Io(e.to_string()))?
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
    async fn restores_only_the_selected_folder_with_a_fresh_scoped_handle() {
        let (db, owner) = chat().await;
        let dir = tempfile::tempdir().unwrap();
        let projects = Projects::default();
        let path = dir.path().to_str().unwrap();
        assert!(restore(&db, &projects, path).await.unwrap().is_none());
        assert!(promote(&db, &projects, path, &owner).await.is_err());
        assert!(access(&db, &projects, path, true).await.is_err());
        assert!(restore(&db, &projects, &owner).await.unwrap().is_none());

        let info = attach_selected(&db, &projects, dir.path().into(), &owner)
            .await
            .unwrap();
        access(&db, &projects, &info.id, true).await.unwrap();
        drop(projects);
        fs::write(dir.path().join("note"), "selected").unwrap();
        let projects = Projects::default();
        let restored = restore(&db, &projects, &owner).await.unwrap().unwrap();
        assert_ne!(restored.id, info.id);
        assert_eq!(restored.root, path);
        assert!(restored.writable);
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
        assert!(access(&db, &projects, &old.id, true).await.is_err());
        disconnect(&db, &projects, &old.id).await.unwrap();
        let saved = restore(&db, &Projects::default(), &owner)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(saved.root, new.root);
        assert!(!saved.writable);
    }

    #[tokio::test]
    async fn draft_survives_failed_creation_or_submission_but_not_a_used_chat_deletion() {
        let (db, owner) = chat().await;
        let projects = Projects::default();
        let dir = tempfile::tempdir().unwrap();
        let draft = attach_selected(&db, &projects, dir.path().into(), "new:d")
            .await
            .unwrap();
        access(&db, &projects, &draft.id, true).await.unwrap();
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
                .writable
        );
        let grant = projects
            .grant(&draft.id, &retry, CancelFlag::default())
            .unwrap();
        repo::delete_conversation(&db, &retry).await.unwrap();
        projects.deleted(&retry);
        assert!(grant.list("").is_err());
        assert!(projects.access(&draft.id, true).is_err());
    }
}
