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
    let model = validate_model(&settings.model)?;
    let base_url = validate_base_url(settings.base_url.as_deref())?;
    let api_key = settings.api_key.map(|key| key.trim().to_string());
    let mut db = db.inner().clone();

    match load_config(&db).await {
        Ok(mut existing) => {
            let api_key = api_key.unwrap_or_else(|| existing.api_key.clone());
            existing
                .update()
                .model(model)
                .api_key(api_key)
                .base_url(base_url)
                .exec(&mut db)
                .await?;
        }
        Err(AppError::NotConfigured) => {
            AiConfig::create()
                .model(model)
                .api_key(api_key.unwrap_or_default())
                .base_url(base_url)
                .exec(&mut db)
                .await?;
        }
        Err(e) => return Err(e),
    }
    Ok(())
}

fn validate_model(model: &str) -> AppResult<String> {
    let model = model.trim();
    match model.split_once('/') {
        Some((vendor, name)) if !vendor.is_empty() && !name.trim().is_empty() => {
            Ok(model.to_string())
        }
        _ => Err(AppError::Invalid(
            "model must look like `vendor/model`, e.g. `openai/gpt-5.5`".into(),
        )),
    }
}

/// Empty means "use the provider default"; anything else must be an http(s) URL.
fn validate_base_url(url: Option<&str>) -> AppResult<Option<String>> {
    let Some(url) = url.map(str::trim).filter(|u| !u.is_empty()) else {
        return Ok(None);
    };
    let lower = url.to_ascii_lowercase();
    let host = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"));
    match host {
        Some(host) if !host.is_empty() && !url.chars().any(char::is_whitespace) => {
            Ok(Some(url.trim_end_matches('/').to_string()))
        }
        _ => Err(AppError::Invalid(
            "base URL must be a full http:// or https:// URL".into(),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_models() {
        assert_eq!(
            validate_model(" openai/gpt-5.5 ").unwrap(),
            "openai/gpt-5.5"
        );
        assert_eq!(validate_model("openrouter/a/b").unwrap(), "openrouter/a/b");
        assert!(validate_model("gpt-5.5").is_err());
        assert!(validate_model("/gpt").is_err());
        assert!(validate_model("openai/ ").is_err());
    }

    #[test]
    fn validates_base_urls() {
        assert_eq!(validate_base_url(None).unwrap(), None);
        assert_eq!(validate_base_url(Some("  ")).unwrap(), None);
        assert_eq!(
            validate_base_url(Some("http://localhost:1234/v1/"))
                .unwrap()
                .as_deref(),
            Some("http://localhost:1234/v1")
        );
        assert!(validate_base_url(Some("localhost:1234")).is_err());
        assert!(validate_base_url(Some("https://")).is_err());
        assert!(validate_base_url(Some("https://a b")).is_err());
    }
}
