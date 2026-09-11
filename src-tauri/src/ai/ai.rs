use std::fs;

use futures::StreamExt;
use rig::agent::MultiTurnStreamItem;
use rig::client::AgentClientExt;
use rig::providers::openai;
use rig::streaming::{StreamedAssistantContent, StreamingPrompt};
use serde::Deserialize;
use tauri::ipc::Channel;
use toasty::Db;

#[derive(Debug, Deserialize, toasty::Model)]
struct AiConfig {
    #[key]
    #[auto]
    #[serde(default)]
    id: u64,

    api_key: String,
    endpoint: String,
    model_name: String,
}

fn get_config() -> Result<AiConfig, Box<dyn std::error::Error>> {
    println!("cwd = {}", std::env::current_dir()?.display());

    let contents = fs::read_to_string("config.json")?;
    let config: AiConfig = serde_json::from_str(&contents)?;

    Ok(config)
}

pub async fn stream_response(
    prompt: String,
    channel: Channel<String>,
    mut _db: Db,
) -> Result<(), Box<dyn std::error::Error>> {
    let config = get_config()?;

    // if prompt == "testing" {
    //     toasty::create!(AiConfig {
    //         api_key: config.api_key.clone(),
    //         endpoint: config.endpoint.clone(),
    //         model_name: config.model_name.clone()
    //     })
    //     .exec(&mut db)
    //     .await?;
    // }

    let client = openai::Client::builder()
        .api_key(config.api_key)
        .base_url(config.endpoint)
        .build()?
        .completions_api();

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

            MultiTurnStreamItem::FinalResponse(_) => {
                break;
            }

            _ => {}
        }
    }

    Ok(())
}
