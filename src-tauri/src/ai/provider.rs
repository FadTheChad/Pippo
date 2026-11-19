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
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::error::{AppError, AppResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum ProviderKind {
    Openai,
    Anthropic,
    Gemini,
    Openrouter,
    Ollama,
    Deepseek,
    OpenaiCompatible,
}

impl ProviderKind {
    const ALL: [Self; 7] = [
        Self::Openai,
        Self::Anthropic,
        Self::Gemini,
        Self::Openrouter,
        Self::Ollama,
        Self::Deepseek,
        Self::OpenaiCompatible,
    ];

    /// Stored form; matches the serialized name and migration 2.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Openai => "openai",
            Self::Anthropic => "anthropic",
            Self::Gemini => "gemini",
            Self::Openrouter => "openrouter",
            Self::Ollama => "ollama",
            Self::Deepseek => "deepseek",
            Self::OpenaiCompatible => "openaiCompatible",
        }
    }

    pub fn parse(s: &str) -> AppResult<Self> {
        Self::ALL
            .into_iter()
            .find(|kind| kind.as_str() == s)
            .ok_or_else(|| AppError::Database(format!("unknown provider kind `{s}`")))
    }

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

pub fn connect(connection: &Connection, model: &str) -> AppResult<DynModel<Completion>> {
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
        .ok_or_else(|| AppError::Provider(format!("rig cannot connect to {}", kind.as_str())))?;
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
    fn kinds_round_trip_through_storage_and_reach_rig() {
        for kind in ProviderKind::ALL {
            assert_eq!(ProviderKind::parse(kind.as_str()).unwrap(), kind);
            assert_eq!(
                serde_json::to_value(kind).unwrap(),
                serde_json::Value::String(kind.as_str().into())
            );
            if let Some(vendor) = kind.vendor() {
                assert!(ProviderId::catalog(vendor).is_some(), "{vendor}");
            }
        }
        assert!(ProviderKind::parse("nope").is_err());
    }
}
