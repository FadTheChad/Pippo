use crate::ai::projects::{ProjectInfo, Projects};
use crate::error::{AppError, AppResult};
use tauri::State;
use tauri_plugin_dialog::DialogExt;

// The webview can request a picker, never supply an arbitrary filesystem root.
#[tauri::command]
#[specta::specta]
pub async fn attach_project(
    context: String,
    app: tauri::AppHandle,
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
    let projects = projects.inner().clone();
    tokio::task::spawn_blocking(move || projects.attach(root, &context))
        .await
        .map_err(|e| AppError::Io(e.to_string()))?
        .map(Some)
}

#[tauri::command]
#[specta::specta]
pub async fn project_access(
    id: String,
    writable: bool,
    projects: State<'_, Projects>,
) -> AppResult<ProjectInfo> {
    projects.access(&id, writable)
}

#[tauri::command]
#[specta::specta]
pub async fn disconnect_project(id: String, projects: State<'_, Projects>) -> AppResult<()> {
    projects.disconnect(&id);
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
