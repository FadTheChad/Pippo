use super::{required, run};
use crate::db::models::{AppSetting, Conversation, Provider};
use crate::error::AppResult;
use toasty::Db;

const DEFAULT_PROVIDER_KEY: &str = "default_provider_id";
const DEFAULT_MODEL_KEY: &str = "default_model";

pub async fn save_profile(
    db: &Db,
    existing: Option<Provider>,
    id: &str,
    kind: crate::db::models::ProviderKind,
    name: &str,
    base_url: Option<String>,
) -> AppResult<Provider> {
    if let Some(mut profile) = existing {
        profile
            .update()
            .name(name)
            .base_url(base_url)
            .exec(&mut db.clone())
            .await?;
        Ok(profile)
    } else {
        run(
            db,
            Provider::create()
                .id(id)
                .kind(kind)
                .name(name)
                .base_url(base_url)
                .created_at(super::now_ms()),
        )
        .await
    }
}

/// Providers, oldest first.
pub async fn list_providers(db: &Db) -> AppResult<Vec<Provider>> {
    run(
        db,
        Provider::all().order_by(Provider::fields().created_at().asc()),
    )
    .await
}

pub async fn get_provider(db: &Db, id: &str) -> AppResult<Provider> {
    required(db, Provider::filter_by_id(id).first(), "provider").await
}

/// Deletes a provider and clears the default model if it pointed there.
pub async fn delete_provider(db: &Db, id: &str) -> AppResult<()> {
    super::transaction(db, async move |tx| {
        Provider::filter_by_id(id).delete().exec(tx).await?;
        if setting(tx, DEFAULT_PROVIDER_KEY).await?.as_deref() == Some(id) {
            for key in [DEFAULT_PROVIDER_KEY, DEFAULT_MODEL_KEY] {
                AppSetting::filter_by_key(key).delete().exec(tx).await?;
            }
        }
        Ok(())
    })
    .await
}

/// `(provider_id, model)` of the last picked model, if any.
pub async fn default_model(db: &Db) -> AppResult<Option<(String, String)>> {
    super::transaction(db, async |tx| {
        let provider = setting(tx, DEFAULT_PROVIDER_KEY).await?;
        let model = setting(tx, DEFAULT_MODEL_KEY).await?;
        Ok(provider.zip(model))
    })
    .await
}

/// Remembers the model on the conversation and as the default for new chats.
pub async fn set_conversation_model(
    db: &Db,
    conversation_id: &str,
    provider_id: &str,
    model: &str,
) -> AppResult<()> {
    super::transaction(db, async move |tx| {
        Conversation::filter_by_id(conversation_id)
            .update()
            .model_provider_id(Some(provider_id.to_owned()))
            .model(Some(model.to_owned()))
            .exec(tx)
            .await?;
        put_default_model(tx, provider_id, model).await?;
        Ok(())
    })
    .await
}

/// Sets the model new chats start with, without touching any conversation.
pub async fn set_default_model(db: &Db, provider_id: &str, model: &str) -> AppResult<()> {
    super::transaction(db, async move |tx| {
        put_default_model(tx, provider_id, model).await?;
        Ok(())
    })
    .await
}

async fn put_default_model(
    exec: &mut dyn toasty::Executor,
    provider_id: &str,
    model: &str,
) -> AppResult<()> {
    for (key, value) in [
        (DEFAULT_PROVIDER_KEY, provider_id),
        (DEFAULT_MODEL_KEY, model),
    ] {
        AppSetting::filter_by_key(key).delete().exec(exec).await?;
        AppSetting::create()
            .key(key)
            .value(value)
            .exec(exec)
            .await?;
    }
    Ok(())
}

async fn setting(exec: &mut dyn toasty::Executor, key: &str) -> AppResult<Option<String>> {
    Ok(AppSetting::filter_by_key(key)
        .first()
        .exec(exec)
        .await?
        .map(|s| s.value))
}
