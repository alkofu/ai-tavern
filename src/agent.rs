use crate::args::Cli;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Serialize)]
struct ChatRequest<'a> {
    model: &'a str,
    messages: &'a [Message],
    stream: bool,
    think: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct Message {
    role: String,
    content: String,
}

#[derive(Deserialize)]
struct ChatResponse {
    message: Message,
}

/// Stateful chat client for Ollama's `/api/chat` endpoint.
pub struct Agent {
    client: Client,
    url: String,
    model: String,
    messages: Vec<Message>,
}

impl Agent {
    /// Creates a new agent configured from parsed CLI flags and env vars.
    pub fn new(cli: &Cli) -> Result<Self, Box<dyn std::error::Error>> {
        let client = Client::builder()
            .timeout(Duration::from_secs(300))
            .build()?;
        let url = format!("{}/api/chat", cli.ollama_base_url.trim_end_matches('/'));

        Ok(Self {
            client,
            url,
            model: cli.ollama_model.clone(),
            messages: Vec::new(),
        })
    }

    /// Appends `prompt` to the conversation, queries Ollama, and returns the reply.
    pub async fn ask(&mut self, prompt: &str) -> Result<String, Box<dyn std::error::Error>> {
        self.messages.push(Message {
            role: "user".to_string(),
            content: prompt.to_string(),
        });

        let payload = ChatRequest {
            model: &self.model,
            messages: &self.messages,
            stream: false,
            think: false,
        };

        let result = self.client.post(&self.url).json(&payload).send().await;

        let response = match result {
            Ok(res) => res,
            Err(err) => {
                self.messages.pop();
                return Err(err.into());
            }
        };

        let parsed = match response.error_for_status() {
            Ok(res) => res.json::<ChatResponse>().await,
            Err(err) => {
                self.messages.pop();
                return Err(err.into());
            }
        };

        match parsed {
            Ok(body) => {
                let reply = body.message.content.clone();
                self.messages.push(body.message);
                Ok(reply)
            }
            Err(err) => {
                self.messages.pop();
                Err(err.into())
            }
        }
    }
}
