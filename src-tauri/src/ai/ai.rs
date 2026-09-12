use futures::StreamExt;
use rig::agent::MultiTurnStreamItem;
use rig::client::AgentClientExt;
use rig::providers::openai;
use rig::streaming::{StreamedAssistantContent, StreamingPrompt};
use serde::Deserialize;
use tauri::ipc::Channel;
use toasty::Db;
use tokio::sync::RwLock;

#[derive(Debug, Deserialize, toasty::Model, Clone, PartialEq)]
struct AiConfig {
    #[key]
    #[auto]
    #[serde(default)]
    id: u64,

    api_key: String,
    endpoint: String,
    model_name: String,
}

async fn get_config(mut db: Db) -> Result<AiConfig, Box<dyn std::error::Error>> {
    println!("cwd = {}", std::env::current_dir()?.display());

    let config = AiConfig::all().first().exec(&mut db).await?;

    Ok(config.unwrap())
}

struct CachedClient {
    config: AiConfig,
    client: openai::Client,
}

/// Owns the rig OpenAI client and only rebuilds it (fresh TLS + connection
/// pool) when the stored `AiConfig` actually changes. Put one in Tauri's
/// managed state and share it across commands: `app.manage(AiService::new())`.
#[derive(Default)]
pub struct AiService {
    cache: RwLock<Option<CachedClient>>,
}

impl AiService {
    pub fn new() -> Self {
        Self::default()
    }

    async fn client_for(
        &self,
        config: &AiConfig,
    ) -> Result<openai::Client, Box<dyn std::error::Error>> {
        // Fast path: config unchanged, reuse the cached client.
        if let Some(cached) = self.cache.read().await.as_ref() {
            if &cached.config == config {
                return Ok(cached.client.clone());
            }
        }

        // Slow path: rebuild. Re-check after acquiring the write lock in
        // case another task raced us here and already rebuilt it.
        let mut cache = self.cache.write().await;
        if let Some(cached) = cache.as_ref() {
            if &cached.config == config {
                return Ok(cached.client.clone());
            }
        }

        let client = openai::Client::builder()
            .api_key(config.api_key.clone())
            .base_url(config.endpoint.clone())
            .build()?;

        *cache = Some(CachedClient {
            config: config.clone(),
            client: client.clone(),
        });
        Ok(client)
    }

    pub async fn stream_response(
        &self,
        prompt: String,
        channel: Channel<String>,
        db: Db,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let config = get_config(db).await?;
        let client = self.client_for(&config).await?.completions_api();

        let agent = client
            .agent(config.model_name)
            .preamble("You are a helpful assistant.")
            .temperature(1.0)
            .build();

        let mut stream = agent.stream_prompt(prompt).await;

        while let Some(item) = stream.next().await {
            match item? {
                MultiTurnStreamItem::StreamAssistantItem(StreamedAssistantContent::Text(text)) => {
                    channel.send(text.text)?;
                }
                MultiTurnStreamItem::StreamAssistantItem(
                    StreamedAssistantContent::ReasoningDelta {
                        reasoning,
                        id: _,
                        provider_id: _,
                    },
                ) => {
                    print!("{}", reasoning);
                }
                MultiTurnStreamItem::StreamAssistantItem(StreamedAssistantContent::Reasoning {
                    reasoning: _,
                    id: _,
                }) => {
                    println!();
                    println!("Finished Reasoning");
                }
                MultiTurnStreamItem::FinalResponse(_) => break,
                _ => {}
            }
        }

        Ok(())
    }
}
