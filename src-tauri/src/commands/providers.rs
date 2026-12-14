//! Provider profiles, model listing and the default model.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::State;
use toasty::Db;

use crate::ai::provider::{self, Connection};
use crate::db::models::{Provider, ProviderKind};
use crate::db::repo;
use crate::error::{AppError, AppResult};
use crate::secrets::Secrets;

const NAME_MAX_CHARS: usize = 60;
const MODEL_CACHE_TTL: Duration = Duration::from_secs(10 * 60);

/// Provider-native model id, paired with the profile used to access it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ModelRef {
    pub provider_id: String,
    pub model: String,
}

impl ModelRef {
    pub fn from_columns(provider_id: Option<String>, model: Option<String>) -> Option<Self> {
        Some(Self {
            provider_id: provider_id?,
            model: model?,
        })
    }
}

/// A provider profile as shown in the UI. The API key never leaves the backend.
#[derive(Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ProviderDto {
    pub id: String,
    pub kind: ProviderKind,
    pub name: String,
    pub base_url: Option<String>,
    pub has_api_key: bool,
}

#[derive(Debug, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SaveProvider {
    /// `None` creates a provider.
    pub id: Option<String>,
    /// Cannot change on update.
    pub kind: ProviderKind,
    pub name: String,
    /// Empty means the kind's default; required for `openaiCompatible`.
    pub base_url: Option<String>,
    /// `None` keeps the stored key, `""` removes it.
    pub api_key: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ModelInfo {
    pub id: String,
    /// Display name when the API provides one.
    pub name: Option<String>,
}

/// Listed models per provider id, so opening the picker does not refetch.
#[derive(Default)]
pub struct ModelCache(Mutex<CacheState>);

#[derive(Default)]
struct CacheState {
    revision: u64,
    entries: HashMap<String, (Instant, Vec<ModelInfo>)>,
}

impl ModelCache {
    fn get(&self, provider_id: &str) -> Option<Vec<ModelInfo>> {
        let cache = self.lock();
        let (at, models) = cache.entries.get(provider_id)?;
        (at.elapsed() < MODEL_CACHE_TTL).then(|| models.clone())
    }

    fn put(&self, provider_id: &str, models: Vec<ModelInfo>, revision: u64) {
        let mut state = self.lock();
        if state.revision == revision {
            state
                .entries
                .insert(provider_id.to_owned(), (Instant::now(), models));
        }
    }

    fn invalidate(&self, provider_id: &str) {
        let mut state = self.lock();
        state.revision += 1;
        state.entries.remove(provider_id);
    }

    fn lock(&self) -> MutexGuard<'_, CacheState> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[tauri::command]
#[specta::specta]
pub async fn list_providers(
    db: State<'_, Db>,
    secrets: State<'_, Secrets>,
) -> AppResult<Vec<ProviderDto>> {
    let providers = repo::list_providers(&db).await?;
    secrets
        .blocking(move |store| {
            Ok(providers
                .into_iter()
                .map(|p| {
                    let has_key = store
                        .get(&p.id)
                        .map(|key| key.is_some())
                        .unwrap_or_else(|e| {
                            eprintln!("Provider unavailable: {e}");
                            false
                        });
                    to_dto(p, has_key)
                })
                .collect())
        })
        .await
}

#[tauri::command]
#[specta::specta]
pub async fn save_provider(
    provider: SaveProvider,
    db: State<'_, Db>,
    secrets: State<'_, Secrets>,
    cache: State<'_, ModelCache>,
) -> AppResult<ProviderDto> {
    save(&db, &secrets, &cache, provider).await
}

#[tauri::command]
#[specta::specta]
pub async fn delete_provider(
    id: String,
    db: State<'_, Db>,
    secrets: State<'_, Secrets>,
    cache: State<'_, ModelCache>,
) -> AppResult<()> {
    delete(&db, &secrets, &cache, &id).await
}

#[tauri::command]
#[specta::specta]
pub async fn list_models(
    provider_id: String,
    refresh: bool,
    db: State<'_, Db>,
    secrets: State<'_, Secrets>,
    cache: State<'_, ModelCache>,
) -> AppResult<Vec<ModelInfo>> {
    if !refresh {
        if let Some(models) = cache.get(&provider_id) {
            return Ok(models);
        }
    }
    let revision = cache.lock().revision;
    let connection = connection(&db, &secrets, &provider_id).await?;
    let mut models = model_infos(provider::list_models(&connection).await?);
    models.retain(|m| provider::chat_model(connection.kind, &m.id));
    cache.put(&provider_id, models.clone(), revision);
    Ok(models)
}

#[tauri::command]
#[specta::specta]
pub async fn get_default_model(db: State<'_, Db>) -> AppResult<Option<ModelRef>> {
    default_model(&db).await
}

#[tauri::command]
#[specta::specta]
pub async fn set_conversation_model(
    conversation_id: String,
    model: ModelRef,
    db: State<'_, Db>,
) -> AppResult<()> {
    let model = clean_model(model)?;
    validate_selection(&db, &model).await?;
    repo::get_conversation(&db, &conversation_id).await?;
    repo::set_conversation_model(&db, &conversation_id, &model.provider_id, &model.model).await
}

async fn validate_selection(db: &Db, model: &ModelRef) -> AppResult<()> {
    let p = repo::get_provider(db, &model.provider_id).await?;
    if !provider::chat_model(p.kind, &model.model) {
        return Err(AppError::Invalid("Choose a text generation model.".into()));
    }
    Ok(())
}

/// Sets the model new chats start with.
#[tauri::command]
#[specta::specta]
pub async fn set_default_model(model: ModelRef, db: State<'_, Db>) -> AppResult<()> {
    let model = clean_model(model)?;
    validate_selection(&db, &model).await?;
    repo::set_default_model(&db, &model.provider_id, &model.model).await
}

/// Resolves a provider and its key for connecting.
pub(super) async fn connection(
    db: &Db,
    secrets: &Secrets,
    provider_id: &str,
) -> AppResult<Connection> {
    let provider = repo::get_provider(db, provider_id).await?;
    Ok(Connection {
        kind: provider.kind,
        api_key: secrets.blocking(move |s| s.get(&provider.id)).await?,
        base_url: provider.base_url,
    })
}

pub(super) fn clean_model(model: ModelRef) -> AppResult<ModelRef> {
    let id = model.model.trim();
    if id.is_empty() {
        return Err(AppError::Invalid("choose a model".into()));
    }
    Ok(ModelRef {
        model: id.to_owned(),
        provider_id: model.provider_id,
    })
}

async fn save(
    db: &Db,
    secrets: &Secrets,
    cache: &ModelCache,
    input: SaveProvider,
) -> AppResult<ProviderDto> {
    let name = input.name.trim();
    if name.is_empty() || name.chars().count() > NAME_MAX_CHARS {
        return Err(AppError::Invalid(format!(
            "name must be 1 to {NAME_MAX_CHARS} characters"
        )));
    }
    let base_url = validate_base_url(input.base_url.as_deref())?;
    if input.kind == ProviderKind::OpenaiCompatible && base_url.is_none() {
        return Err(AppError::Invalid(
            "an OpenAI-compatible provider needs a base URL".into(),
        ));
    }
    let existing = match &input.id {
        Some(id) => Some(repo::get_provider(db, id).await?),
        None => None,
    };
    if existing.as_ref().is_some_and(|p| p.kind != input.kind) {
        return Err(AppError::Invalid("a provider's kind cannot change".into()));
    }
    let id = input.id.unwrap_or_else(repo::new_id);

    let account = id.clone();
    let (old, has_key) = secrets
        .blocking(move |s| {
            let old = s.get(&account)?;
            let has = match input.api_key.as_deref().map(str::trim) {
                None => old.is_some(),
                Some("") => {
                    s.delete(&account)?;
                    false
                }
                Some(key) => {
                    s.set(&account, key)?;
                    true
                }
            };
            Ok((old, has))
        })
        .await?;
    let provider = match repo::save_profile(db, existing, &id, input.kind, name, base_url).await {
        Ok(p) => p,
        Err(e) => {
            restore_key(secrets, id, old).await?;
            return Err(e);
        }
    };
    cache.invalidate(&id);
    Ok(to_dto(provider, has_key))
}

async fn restore_key(secrets: &Secrets, id: String, previous: Option<String>) -> AppResult<()> {
    secrets
        .blocking(move |s| match previous {
            Some(key) => s.set(&id, &key),
            None => s.delete(&id),
        })
        .await
}

async fn delete(db: &Db, secrets: &Secrets, cache: &ModelCache, id: &str) -> AppResult<()> {
    repo::get_provider(db, id).await?;
    let account = id.to_owned();
    let old = secrets
        .blocking(move |s| {
            let old = s.get(&account)?;
            s.delete(&account)?;
            Ok(old)
        })
        .await?;
    if let Err(e) = repo::delete_provider(db, id).await {
        restore_key(secrets, id.to_owned(), old).await?;
        return Err(e);
    }
    cache.invalidate(id);
    Ok(())
}

async fn default_model(db: &Db) -> AppResult<Option<ModelRef>> {
    let Some((provider_id, model)) = repo::default_model(db).await? else {
        return Ok(None);
    };
    match repo::get_provider(db, &provider_id).await {
        Ok(_) => Ok(Some(ModelRef { provider_id, model })),
        Err(AppError::NotFound(_)) => Ok(None),
        Err(e) => Err(e),
    }
}

fn to_dto(provider: Provider, has_api_key: bool) -> ProviderDto {
    ProviderDto {
        has_api_key,
        kind: provider.kind,
        id: provider.id,
        name: provider.name,
        base_url: provider.base_url,
    }
}

/// Sorted by id and deduplicated; names that only repeat the id are dropped.
fn model_infos(models: impl IntoIterator<Item = rig::model::ModelInfo>) -> Vec<ModelInfo> {
    let mut models: Vec<ModelInfo> = models
        .into_iter()
        .filter(|m| !m.id.trim().is_empty())
        .map(|m| {
            let name = m.name.filter(|n| !n.trim().is_empty() && *n != m.id);
            ModelInfo { id: m.id, name }
        })
        .collect();
    models.sort_by(|a, b| a.id.cmp(&b.id));
    models.dedup_by(|a, b| a.id == b.id);
    models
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
    use crate::db::models::Conversation;

    async fn test_db() -> Db {
        crate::db::open_url("sqlite::memory:").await.unwrap()
    }

    fn input(id: Option<&str>, kind: ProviderKind, api_key: Option<&str>) -> SaveProvider {
        SaveProvider {
            id: id.map(Into::into),
            kind,
            name: " Work ".into(),
            base_url: None,
            api_key: api_key.map(Into::into),
        }
    }

    #[test]
    fn model_ref_requires_both_columns() {
        let provider = || Some("p".to_owned());
        let model = || Some("m".to_owned());
        assert_eq!(ModelRef::from_columns(None, None), None);
        assert_eq!(ModelRef::from_columns(provider(), None), None);
        assert_eq!(ModelRef::from_columns(None, model()), None);
        assert_eq!(
            ModelRef::from_columns(provider(), model()),
            Some(ModelRef {
                provider_id: "p".into(),
                model: "m".into()
            })
        );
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

    #[test]
    fn model_lists_are_sorted_deduped_and_named_only_when_useful() {
        let listed = vec![
            rig::model::ModelInfo::from_id("b"),
            rig::model::ModelInfo::new("a", "Model A"),
            rig::model::ModelInfo::new("c", "c"),
            rig::model::ModelInfo::from_id("b"),
            rig::model::ModelInfo::from_id(" "),
        ];
        let info = |id: &str, name: Option<&str>| ModelInfo {
            id: id.into(),
            name: name.map(Into::into),
        };
        assert_eq!(
            model_infos(listed),
            [info("a", Some("Model A")), info("b", None), info("c", None)]
        );
    }

    #[tokio::test]
    async fn saves_updates_and_deletes_providers_with_their_keys() {
        let (db, secrets, cache) = (test_db().await, Secrets::memory(), ModelCache::default());

        let created = save(
            &db,
            &secrets,
            &cache,
            input(None, ProviderKind::Openai, Some(" sk ")),
        )
        .await
        .unwrap();
        assert_eq!(created.name, "Work");
        assert!(created.has_api_key);
        assert_eq!(secrets.get(&created.id).unwrap().as_deref(), Some("sk"));

        let id = Some(created.id.as_str());
        let kept = save(&db, &secrets, &cache, input(id, ProviderKind::Openai, None))
            .await
            .unwrap();
        assert!(kept.has_api_key);
        let cleared = save(
            &db,
            &secrets,
            &cache,
            input(id, ProviderKind::Openai, Some("")),
        )
        .await
        .unwrap();
        assert!(!cleared.has_api_key);
        assert!(matches!(
            save(
                &db,
                &secrets,
                &cache,
                input(id, ProviderKind::Anthropic, None)
            )
            .await,
            Err(AppError::Invalid(_))
        ));

        secrets.set(&created.id, "sk").unwrap();
        let mut conn = db.clone();
        let conv = repo::create_conversation(&db).await.unwrap();
        repo::set_conversation_model(&db, &conv.id, &created.id, "gpt")
            .await
            .unwrap();
        assert_eq!(
            default_model(&db).await.unwrap(),
            Some(ModelRef {
                provider_id: created.id.clone(),
                model: "gpt".into()
            })
        );

        delete(&db, &secrets, &cache, &created.id).await.unwrap();
        assert!(repo::list_providers(&db).await.unwrap().is_empty());
        assert_eq!(secrets.get(&created.id).unwrap(), None);
        assert_eq!(default_model(&db).await.unwrap(), None);
        // Conversations keep their stale reference.
        let conv = Conversation::filter_by_id(&conv.id)
            .first()
            .exec(&mut conn)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(conv.model_provider_id, Some(created.id.clone()));
        assert!(matches!(
            delete(&db, &secrets, &cache, &created.id).await,
            Err(AppError::NotFound(_))
        ));
    }

    #[tokio::test]
    async fn rejects_invalid_providers() {
        let (db, secrets, cache) = (test_db().await, Secrets::memory(), ModelCache::default());
        let mut blank = input(None, ProviderKind::Openai, None);
        blank.name = "  ".into();
        let mut long = input(None, ProviderKind::Openai, None);
        long.name = "x".repeat(NAME_MAX_CHARS + 1);
        let no_url = input(None, ProviderKind::OpenaiCompatible, None);
        for bad in [blank, long, no_url] {
            assert!(matches!(
                save(&db, &secrets, &cache, bad).await,
                Err(AppError::Invalid(_))
            ));
        }
        assert!(matches!(
            save(
                &db,
                &secrets,
                &cache,
                input(Some("missing"), ProviderKind::Openai, None)
            )
            .await,
            Err(AppError::NotFound(_))
        ));
        assert!(repo::list_providers(&db).await.unwrap().is_empty());
    }

    #[test]
    fn cache_expires_and_invalidates() {
        let cache = ModelCache::default();
        cache.put("p", vec![], 0);
        assert_eq!(cache.get("p"), Some(vec![]));
        cache.invalidate("p");
        cache.put("p", vec![], 0);
        assert_eq!(cache.get("p"), None);
        cache
            .lock()
            .entries
            .insert("p".into(), (Instant::now() - MODEL_CACHE_TTL, vec![]));
        assert_eq!(cache.get("p"), None);
    }
}
