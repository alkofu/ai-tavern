use crate::Cli;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Serialize)]
struct ChatRequest<'a> {
    model: &'a str,
    messages: Vec<Message<'a>>,
    stream: bool,
}

#[derive(Serialize)]
struct Message<'a> {
    role: &'a str,
    content: &'a str,
}

#[derive(Deserialize)]
struct ChatResponse {
    message: OwnedMessage,
}

#[derive(Deserialize)]
struct OwnedMessage {
    content: String,
}

pub async fn say_hi(cli: &Cli) -> Result<String, Box<dyn std::error::Error>> {
    let base_url = cli.ollama_base_url.clone();
    let model = cli.ollama_model.clone();
    let client = Client::builder().timeout(Duration::from_secs(60)).build()?;

    let payload = ChatRequest {
        model: &model,
        messages: vec![Message {
            role: "user",
            content: "Hello, AI!",
        }],
        stream: false,
    };

    let response = client
        .post(format!("{}/api/chat", base_url.trim_end_matches('/')))
        .json(&payload)
        .send()
        .await?
        .error_for_status()?
        .json::<ChatResponse>()
        .await?;

    Ok(response.message.content)
}
