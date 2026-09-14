use super::StreamEvent;
use futures::StreamExt;
use rig::agent::MultiTurnStreamItem;
use rig::client::AgentClientExt;
use rig::message::ToolResultContent;
use rig::providers::openai;
use rig::streaming::{
    StreamedAssistantContent, StreamedUserContent, StreamingPrompt, ToolCallDeltaContent,
};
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

// Rather than building the client everytime we send a req to ai, we only build it when AiConfig changes.
// Agent can be built every req tho (i think)
struct CachedClient {
    config: AiConfig,
    client: openai::Client,
}

#[derive(Default)]
pub struct AiService {
    cache: RwLock<Option<CachedClient>>,
}

impl AiService {
    pub fn new() -> Self {
        Self::default()
    }

    async fn get_client(
        &self,
        config: &AiConfig,
    ) -> Result<openai::Client, Box<dyn std::error::Error>> {
        // Fast path: config unchanged, reuse the cached client.
        if let Some(cached) = self.cache.read().await.as_ref() {
            if &cached.config == config {
                return Ok(cached.client.clone());
            }
        }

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
        channel: Channel<StreamEvent>,
        db: Db,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let config = get_config(db).await?;
        let client = self.get_client(&config).await?.completions_api();

        let agent = client
            .agent(config.model_name)
            .preamble("You are a helpful assistant.")
            .temperature(1.0)
            .tool(super::tools::GetPackage)
            .build();

        let mut stream = agent.stream_prompt(prompt).max_turns(10).await;

        while let Some(item) = stream.next().await {
            match item? {
                MultiTurnStreamItem::StreamAssistantItem(content) => match content {
                    StreamedAssistantContent::Text(text) => {
                        channel.send(StreamEvent::TextDelta { text: text.text })?;
                    }
                    StreamedAssistantContent::ReasoningDelta { reasoning, .. } => {
                        channel.send(StreamEvent::ReasoningDelta { text: reasoning })?;
                    }
                    StreamedAssistantContent::Reasoning { .. } => {
                        channel.send(StreamEvent::ReasoningDone)?;
                    }
                    StreamedAssistantContent::ToolCall {
                        tool_call,
                        internal_call_id,
                    } => {
                        let arguments = serde_json::to_string(&tool_call.function.arguments)
                            .unwrap_or_default();
                        channel.send(StreamEvent::ToolCallStart {
                            id: internal_call_id,
                            name: tool_call.function.name,
                            arguments,
                        })?;
                    }
                    StreamedAssistantContent::ToolCallDelta {
                        internal_call_id,
                        content,
                    } => {
                        let delta = match content {
                            ToolCallDeltaContent::Name(n) => n,
                            ToolCallDeltaContent::Delta(fragment) => fragment,
                        };
                        channel.send(StreamEvent::ToolCallDelta {
                            id: internal_call_id,
                            delta,
                        })?;
                    }
                    _ => {}
                },
                MultiTurnStreamItem::StreamUserItem(StreamedUserContent::ToolResult {
                    tool_result,
                    internal_call_id,
                }) => {
                    let result = tool_result
                        .content
                        .iter()
                        .map(|c| match c {
                            ToolResultContent::Text(t) => t.text.clone(),
                            ToolResultContent::Image(_) => "[image]".to_string(),
                            ToolResultContent::Json { value } => value.to_string(),
                        })
                        .collect::<Vec<_>>()
                        .join("\n");

                    channel.send(StreamEvent::ToolResult {
                        id: internal_call_id,
                        result,
                    })?;
                }
                MultiTurnStreamItem::FinalResponse(_) => {
                    channel.send(StreamEvent::Done)?;
                    break;
                }
                _ => {}
            }
        }

        Ok(())
    }
}
