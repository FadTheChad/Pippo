//! Runtime provider selection.
//!
//! `config.model` is a `vendor/model` reference. Two cases:
//! - `openai/<model>` **with a base URL** is treated as a generic
//!   OpenAI-compatible server (LM Studio, vLLM, llama.cpp, proxies…) and is
//!   forced onto `POST {base}/chat/completions`, since most of those servers
//!   do not implement the newer Responses API.
//! - Anything else goes through rig's catalog, which picks the vendor's
//!   native protocol and endpoint.

use rig::catalog::Catalog;
use rig::operation::Completion;
use rig::prelude::DynModel;
use rig::providers::openai::{OpenAIConfig, Route};
use rig::providers::registry::ConnectOptions;

use crate::db::models::AiConfig;
use crate::error::{AppError, AppResult};

pub fn connect(config: &AiConfig) -> AppResult<DynModel<Completion>> {
    let (vendor, model) = config
        .model
        .split_once('/')
        .ok_or_else(|| AppError::Invalid("model must look like `vendor/model`".into()))?;
    let base_url = config
        .base_url
        .as_deref()
        .map(str::trim)
        .filter(|u| !u.is_empty());

    match (vendor, base_url) {
        ("openai", Some(url)) => Ok(openai_compatible(&config.api_key, url, model)),
        _ => via_catalog(config, base_url),
    }
}

/// OpenAI-compatible server on the Chat Completions endpoint.
fn openai_compatible(api_key: &str, base_url: &str, model: &str) -> DynModel<Completion> {
    OpenAIConfig::new(api_key)
        .with_base_url(base_url)
        .with_route(Route::Chat)
        .client()
        .completion(model)
        .into()
}

fn via_catalog(config: &AiConfig, base_url: Option<&str>) -> AppResult<DynModel<Completion>> {
    let mut options = ConnectOptions::new().api_key(config.api_key.clone());
    if let Some(url) = base_url {
        options = options.base_url(url);
    }
    Catalog::builtin()
        .connect_with(config.model.as_str(), options)
        .map_err(|e| AppError::Provider(e.to_string()))
}
