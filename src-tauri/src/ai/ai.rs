use futures::StreamExt;
use rig::agent::MultiTurnStreamItem;
use rig::client::AgentClientExt;
use rig::providers::openai;
use rig::streaming::{StreamedAssistantContent, StreamingPrompt};

pub async fn stream_response() -> Result<(), Box<dyn std::error::Error>> {
    let client = openai::Client::builder()
        .api_key("test")
        .base_url("test")
        .build()?;

    let agent = client
        .agent("gpt-5.5")
        .preamble("You are a helpful assistant.")
        .temperature(0.7)
        .build();

    let mut stream = agent
        .stream_prompt("Tell me a short story about a robot.")
        .await;

    while let Some(item) = stream.next().await {
        match item? {
            MultiTurnStreamItem::StreamAssistantItem(StreamedAssistantContent::Text(text)) => {
                print!("{}", text.text);
            }
            MultiTurnStreamItem::FinalResponse(_) => println!(),
            _ => {}
        }
    }

    Ok(())
}
