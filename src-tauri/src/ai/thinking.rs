//! Chat effort uses the same named controls for the picker and the request.

use rig::agent::AgentBuilder;
use rig::catalog::{Catalog, ModelSpec};
use rig::completion::{Effort, Reasoning};
use rig::providers::{ollama, registry::ProviderId};
use serde::{Deserialize, Serialize};
use specta::Type;

use super::provider;
use crate::db::models::ProviderKind;
use crate::error::{AppError, AppResult};

/// An explicit override. `None` leaves the provider's default untouched.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum Thinking {
    Off,
    Minimal,
    Low,
    Medium,
    High,
    ExtraHigh,
    Max,
}

fn thinking_spec(kind: ProviderKind, model: &str) -> Option<&'static ModelSpec> {
    if kind != ProviderKind::Ollama {
        return provider::spec(kind, model);
    }

    // The native Ollama client bypasses provider::spec, but Rig also lists
    // Ollama models. Only the default tag is interchangeable with a bare id.
    let vendor = ProviderId::catalog(ollama::PROVIDER_NAME)?;
    let catalog = Catalog::builtin();
    catalog.get_exact(vendor, model).or_else(|| {
        let bare = model
            .strip_suffix(":latest")
            .filter(|id| !id.contains(':'))?;
        catalog.get_exact(vendor, bare)
    })
}

fn fallback() -> [(Thinking, Reasoning); 7] {
    [
        (Thinking::Off, Reasoning::Off),
        (Thinking::Minimal, Reasoning::Effort(Effort::Minimal)),
        (Thinking::Low, Reasoning::Effort(Effort::Low)),
        (Thinking::Medium, Reasoning::Effort(Effort::Medium)),
        (Thinking::High, Reasoning::Effort(Effort::High)),
        (Thinking::ExtraHigh, Reasoning::Effort(Effort::XHigh)),
        (Thinking::Max, Reasoning::Effort(Effort::Max)),
    ]
}

fn choices(kind: ProviderKind, model: &str) -> impl Iterator<Item = (Thinking, Reasoning)> {
    thinking_spec(kind, model)
        .into_iter()
        .flat_map(|spec| spec.reasoning.choices())
        .filter_map(move |choice| {
            let reasoning = choice.reasoning?;
            // Native /api/chat accepts fewer levels than some catalog rows.
            if kind == ProviderKind::Ollama
                && !matches!(
                    reasoning,
                    Reasoning::Off
                        | Reasoning::Effort(
                            Effort::Low | Effort::Medium | Effort::High | Effort::Max
                        )
                )
            {
                return None;
            }
            let effort = match choice.name {
                "off" => Thinking::Off,
                "minimal" => Thinking::Minimal,
                "low" => Thinking::Low,
                "medium" => Thinking::Medium,
                "high" => Thinking::High,
                "xhigh" => Thinking::ExtraHigh,
                "max" => Thinking::Max,
                _ => return None,
            };
            Some((effort, reasoning))
        })
}

#[derive(Serialize, Type)]
pub(crate) struct ThinkingOptions {
    levels: Vec<Thinking>,
    fallback: bool,
}

#[tauri::command]
#[specta::specta]
pub(crate) fn thinking_options(kind: ProviderKind, model: String) -> ThinkingOptions {
    let mut levels: Vec<_> = choices(kind, &model).map(|(level, _)| level).collect();
    let unverified = levels.is_empty();
    if unverified {
        levels.extend(fallback().map(|(level, _)| level));
    }
    ThinkingOptions {
        levels,
        fallback: unverified,
    }
}

fn resolve(kind: ProviderKind, model: &str, effort: Thinking) -> AppResult<Reasoning> {
    let mut native = choices(kind, model).peekable();
    let unverified = native.peek().is_none();
    native
        .chain(unverified.then(fallback).into_iter().flatten())
        .find_map(|(level, setting)| (level == effort).then_some(setting))
        .ok_or_else(|| AppError::Invalid("This model does not support that thinking level.".into()))
}

pub(crate) fn configure(
    builder: AgentBuilder,
    kind: ProviderKind,
    model: &str,
    effort: Option<Thinking>,
) -> AppResult<AgentBuilder> {
    match effort {
        None => Ok(builder),
        Some(level) => Ok(builder.reasoning(resolve(kind, model, level)?)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ollama_uses_only_listed_tags_and_native_think_values() {
        let kind = ProviderKind::Ollama;
        assert_eq!(
            thinking_options(kind, "gpt-oss:20b".into()).levels,
            vec![Thinking::Low, Thinking::Medium, Thinking::High]
        );
        assert_eq!(
            resolve(kind, "gpt-oss:20b", Thinking::Medium).unwrap(),
            Reasoning::Effort(Effort::Medium)
        );
        assert_eq!(
            resolve(kind, "gemma4:31b", Thinking::Off).unwrap(),
            Reasoning::Off
        );
        assert!(thinking_options(kind, "gpt-oss:custom".into()).fallback);
        assert!(thinking_options(kind, "gpt-oss:20b:latest".into()).fallback);
        assert!(thinking_options(kind, "qwen3".into()).fallback);
        assert!(resolve(kind, "beam:latest", Thinking::High).is_ok());
        assert!(resolve(kind, "beam:latest", Thinking::ExtraHigh).is_err());
        assert!(resolve(kind, "beam:custom", Thinking::High).is_ok());
    }

    #[test]
    fn vendor_specific_ids_keep_their_own_catalog_choices() {
        assert!(resolve(ProviderKind::Openai, "gpt-5-2025-08-07", Thinking::High).is_ok());
        assert!(resolve(
            ProviderKind::Openrouter,
            "openai/gpt-5",
            Thinking::ExtraHigh
        )
        .is_ok());
        assert!(resolve(ProviderKind::Openai, "gpt-5", Thinking::ExtraHigh).is_err());
        assert!(thinking_options(ProviderKind::Openrouter, "gpt-5".into()).fallback);
    }

    #[test]
    fn the_same_level_can_mean_effort_or_a_token_budget() {
        assert_eq!(
            resolve(ProviderKind::Openai, "gpt-5", Thinking::High).unwrap(),
            Reasoning::Effort(Effort::High)
        );
        assert!(matches!(
            resolve(ProviderKind::Anthropic, "claude-haiku-4-5", Thinking::High).unwrap(),
            Reasoning::Budget { tokens } if tokens > 0
        ));
    }

    #[test]
    fn unsupported_settings_are_neither_offered_nor_sent() {
        let native = thinking_options(ProviderKind::Openai, "gpt-5".into());
        assert!(!native.fallback);
        let options = native.levels;
        assert!(options.contains(&Thinking::High));
        assert!(!options.contains(&Thinking::Max));
        assert!(resolve(ProviderKind::Openai, "gpt-5", Thinking::Max).is_err());
    }

    #[test]
    fn any_provider_without_levels_allows_explicit_overrides_including_off() {
        use ProviderKind::*;
        for kind in [
            OpenaiCompatible,
            Openai,
            Anthropic,
            Openrouter,
            Ollama,
            Deepseek,
            Gemini,
        ] {
            let model = "local/experimental";
            let options = thinking_options(kind, model.into());
            assert!(options.fallback);
            assert_eq!(
                options.levels,
                vec![
                    Thinking::Off,
                    Thinking::Minimal,
                    Thinking::Low,
                    Thinking::Medium,
                    Thinking::High,
                    Thinking::ExtraHigh,
                    Thinking::Max
                ]
            );
            assert_eq!(resolve(kind, model, Thinking::Off).unwrap(), Reasoning::Off);
            assert_eq!(
                resolve(kind, model, Thinking::High).unwrap(),
                Reasoning::Effort(Effort::High)
            );
            assert_eq!(
                resolve(kind, model, Thinking::ExtraHigh).unwrap(),
                Reasoning::Effort(Effort::XHigh)
            );
            assert_eq!(
                resolve(kind, model, Thinking::Max).unwrap(),
                Reasoning::Effort(Effort::Max)
            );
        }
    }
}
