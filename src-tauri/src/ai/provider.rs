//! Connects a provider profile to rig: completion models and model listing.
//!
//! - `openaiCompatible` servers (LM Studio, vLLM, llama.cpp, proxies) are
//!   forced onto `POST {base}/chat/completions`, since most of them do not
//!   implement the newer Responses API.
//! - Ollama uses rig's Ollama client, which defaults to the local daemon.
//! - Every other kind goes through rig's catalog, which picks the vendor's
//!   native protocol and endpoint and knows each model's capabilities.

use rig::catalog::Catalog;
use rig::model::ModelList;
use rig::operation::Completion;
use rig::prelude::DynModel;
use rig::providers::ollama::OllamaConfig;
use rig::providers::openai::{OpenAIConfig, Route};
use rig::providers::registry::{ConnectOptions, ProviderConfig, ProviderId};
use rig::providers::{anthropic, deepseek, gemini, openai, openrouter};

use crate::db::models::ProviderKind;
use crate::error::{AppError, AppResult};

impl ProviderKind {
    /// rig catalog vendor, for the kinds that connect through the catalog.
    fn vendor(self) -> Option<&'static str> {
        match self {
            Self::Openai => Some(openai::PROVIDER_NAME),
            Self::Anthropic => Some(anthropic::PROVIDER_NAME),
            Self::Gemini => Some(gemini::PROVIDER_NAME),
            Self::Openrouter => Some(openrouter::PROVIDER_NAME),
            Self::Deepseek => Some(deepseek::PROVIDER_NAME),
            Self::Ollama | Self::OpenaiCompatible => None,
        }
    }
}

/// A provider profile with its key, ready to connect.
pub struct Connection {
    pub kind: ProviderKind,
    pub base_url: Option<String>,
    pub api_key: Option<String>,
}

pub(crate) fn spec(kind: ProviderKind, model: &str) -> Option<&'static rig::catalog::ModelSpec> {
    Catalog::builtin()
        .get(ProviderId::catalog(kind.vendor()?)?, model)
        .map(|m| m.spec)
}

pub fn chat_model(kind: ProviderKind, model: &str) -> bool {
    spec(kind, model).is_none_or(|s| {
        s.input.text && s.details.kind.is_none() && s.details.output.is_none_or(|out| out.text)
    })
}

pub fn supports_tools(kind: ProviderKind, model: &str) -> bool {
    spec(kind, model).is_none_or(|s| s.tools)
}

/// Conservative UTF-8 byte budget. Leave room for instructions, tools and output.
pub fn input_budget(kind: ProviderKind, model: &str) -> usize {
    let window = spec(kind, model)
        .and_then(|s| s.input_limit())
        .unwrap_or(8192) as usize;
    window.saturating_sub((window / 3).min(8192) + 512)
}

pub fn connect(connection: &Connection, model: &str) -> AppResult<DynModel<Completion>> {
    if !chat_model(connection.kind, model) {
        return Err(AppError::Invalid("Choose a text generation model.".into()));
    }
    match connection.kind {
        ProviderKind::OpenaiCompatible => Ok(openai_compatible(connection)?
            .with_route(Route::Chat)
            .client()
            .completion(model)
            .into()),
        ProviderKind::Ollama => Ok(ollama(connection).client().completion(model).into()),
        kind => {
            let vendor = kind.vendor().expect("catalog kinds have a vendor");
            let mut options = ConnectOptions::new().api_key(required_key(connection)?);
            if let Some(url) = &connection.base_url {
                options = options.base_url(url);
            }
            Catalog::builtin()
                .connect_with(format!("{vendor}/{model}").as_str(), options)
                .map_err(|e| AppError::Provider(e.to_string()))
        }
    }
}

/// Every model the provider serves, in the provider's order.
pub async fn list_models(connection: &Connection) -> AppResult<ModelList> {
    let listed = match connection.kind {
        ProviderKind::OpenaiCompatible => {
            openai_compatible(connection)?.client().list_models().await
        }
        ProviderKind::Ollama => ollama(connection).client().list_models().await,
        kind => match catalog_config(kind, connection)? {
            ProviderConfig::OpenAi(config) => config.client().list_models().await,
            ProviderConfig::Anthropic(config) => config.client().list_models().await,
            ProviderConfig::Gemini(config) => config.client().list_models().await,
        },
    };
    listed.map_err(|e| {
        AppError::Provider(match e {
            rig::error::ProviderError::InvalidAuthentication(_) => {
                "the provider rejected the API key".into()
            }
            e => format!("could not list models: {e}"),
        })
    })
}

fn openai_compatible(connection: &Connection) -> AppResult<OpenAIConfig> {
    let url = connection.base_url.as_deref().ok_or_else(|| {
        AppError::Invalid("an OpenAI-compatible provider needs a base URL".into())
    })?;
    Ok(OpenAIConfig::new(connection.api_key.clone().unwrap_or_default()).with_base_url(url))
}

fn ollama(connection: &Connection) -> OllamaConfig {
    let mut config = OllamaConfig::new();
    if let Some(url) = &connection.base_url {
        config = config.with_base_url(url);
    }
    if let Some(key) = &connection.api_key {
        config = config.with_api_key(key.clone());
    }
    config
}

fn catalog_config(kind: ProviderKind, connection: &Connection) -> AppResult<ProviderConfig> {
    let key = required_key(connection)?;
    let config = kind
        .vendor()
        .and_then(ProviderId::catalog)
        .and_then(|id| id.config(key))
        .ok_or_else(|| AppError::Provider(format!("rig cannot connect to {kind:?}")))?;
    Ok(match &connection.base_url {
        Some(url) => config.with_base_url(url),
        None => config,
    })
}

fn required_key(connection: &Connection) -> AppResult<String> {
    connection.api_key.clone().ok_or(AppError::NotConfigured)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_rejects_embeddings_but_allows_custom_models() {
        assert!(!chat_model(ProviderKind::Openai, "text-embedding-3-small"));
        assert!(chat_model(ProviderKind::OpenaiCompatible, "custom"));
    }

    #[test]
    fn kinds_round_trip_on_the_wire_and_reach_rig() {
        for (kind, wire) in [
            (ProviderKind::Openai, "openai"),
            (ProviderKind::Anthropic, "anthropic"),
            (ProviderKind::Gemini, "gemini"),
            (ProviderKind::Openrouter, "openrouter"),
            (ProviderKind::Ollama, "ollama"),
            (ProviderKind::Deepseek, "deepseek"),
            (ProviderKind::OpenaiCompatible, "openaiCompatible"),
        ] {
            let value = serde_json::Value::String(wire.into());
            assert_eq!(serde_json::to_value(kind).unwrap(), value);
            assert_eq!(serde_json::from_value::<ProviderKind>(value).unwrap(), kind);
            if let Some(vendor) = kind.vendor() {
                assert!(ProviderId::catalog(vendor).is_some(), "{vendor}");
            }
        }
        assert!(serde_json::from_value::<ProviderKind>("nope".into()).is_err());
    }
}
