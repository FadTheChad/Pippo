use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::State;
use toasty::Db;

use super::chat::load_config;
use crate::db::models::AiConfig;
use crate::error::{AppError, AppResult};

/// Config as shown in the UI. The API key never leaves the backend.
#[derive(Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct AiSettings {
    pub model: String,
    pub base_url: Option<String>,
    pub has_api_key: bool,
}

#[derive(Debug, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SaveAiSettings {
    pub model: String,
    pub base_url: Option<String>,
    /// `None` keeps the stored key.
    pub api_key: Option<String>,
}

#[tauri::command]
#[specta::specta]
pub async fn get_ai_settings(db: State<'_, Db>) -> AppResult<Option<AiSettings>> {
    match load_config(&db).await {
        Ok(c) => Ok(Some(AiSettings {
            has_api_key: !c.api_key.is_empty(),
            model: c.model,
            base_url: c.base_url,
        })),
        Err(AppError::NotConfigured) => Ok(None),
        Err(e) => Err(e),
    }
}

#[tauri::command]
#[specta::specta]
pub async fn save_ai_settings(settings: SaveAiSettings, db: State<'_, Db>) -> AppResult<()> {
    if !settings.model.contains('/') {
        return Err(AppError::Invalid(
            "model must look like `vendor/model`, e.g. `openai/gpt-5.5`".into(),
        ));
    }
    let base_url = settings.base_url.filter(|u| !u.trim().is_empty());
    let mut db = db.inner().clone();

    match load_config(&db).await {
        Ok(existing) => {
            let api_key = settings.api_key.unwrap_or_else(|| existing.api_key.clone());
            let mut existing = existing;
            existing
                .update()
                .model(settings.model)
                .api_key(api_key)
                .base_url(base_url)
                .exec(&mut db)
                .await?;
        }
        Err(AppError::NotConfigured) => {
            AiConfig::create()
                .model(settings.model)
                .api_key(settings.api_key.unwrap_or_default())
                .base_url(base_url)
                .exec(&mut db)
                .await?;
        }
        Err(e) => return Err(e),
    }
    Ok(())
}
