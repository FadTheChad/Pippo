//! SQLite persistence (toasty).

pub mod models;
pub mod repo;

use std::path::Path;
use tauri::{AppHandle, Manager};
use toasty::Db;

use crate::error::{AppError, AppResult};

const DB_FILE: &str = "pippo-v2.db";

/// Opens (creating on first run) the database inside the app data dir.
pub async fn init(app: &AppHandle) -> AppResult<Db> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| AppError::Database(e.to_string()))?;
    tokio::fs::create_dir_all(&dir)
        .await
        .map_err(|e| AppError::Database(e.to_string()))?;
    open(&dir.join(DB_FILE)).await
}

async fn open(path: &Path) -> AppResult<Db> {
    // `push_schema` is plain CREATE TABLE, so only run it for a fresh file.
    let is_new = !path.exists();
    let url = format!("sqlite://{}", path.display());

    let db = Db::builder()
        .models(toasty::models!(
            models::AiConfig,
            models::Conversation,
            models::StoredMessage
        ))
        .connect(&url)
        .await?;

    if is_new {
        db.push_schema().await?;
    }
    Ok(db)
}
