mod prompt;
pub mod skills;
mod stream;
pub mod tools;
pub mod types;

use crate::agent::prompt::build_system_prompt;
use crate::agent::stream::read_chat_stream;
use crate::agent::tools::{execute_tool_calls, get_tools_schema};
use crate::agent::types::{ChatRequest, Message};
use crate::args::Cli;
use reqwest::Client;
use serde_json::Value;
use std::error::Error;
use std::io;
use std::time::Duration;

const MAX_TOOL_ROUNDS: usize = 5;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(300);

/// Stateful chat client for Ollama's `/api/chat` endpoint.
pub struct Agent {
    client: Client,
    url: String,
    model: String,
    messages: Vec<Message>,
}

impl Agent {
    /// Creates a new agent configured from parsed CLI flags and env vars.
    ///
    /// # Errors
    ///
    /// Returns an error if the HTTP client cannot be configured.
    pub fn new(cli: &Cli) -> Result<Self, Box<dyn Error>> {
        let client = Client::builder().timeout(REQUEST_TIMEOUT).build()?;
        let url = format!("{}/api/chat", cli.ollama_base_url.trim_end_matches('/'));
        let system_prompt = build_system_prompt();

        Ok(Self {
            client,
            url,
            model: cli.ollama_model.clone(),
            messages: vec![Message::system(&system_prompt)],
        })
    }

    /// Appends `prompt`, executes any requested tools, invokes `on_token`, and stores the turn.
    ///
    /// # Errors
    ///
    /// Returns an error if a request to the Ollama API fails or if the response cannot be parsed.
    pub async fn ask<F>(&mut self, prompt: &str, mut on_token: F) -> Result<String, Box<dyn Error>>
    where
        F: FnMut(&str) -> io::Result<()>,
    {
        let rollback_len = self.messages.len();
        self.messages.push(Message::user(prompt));

        let tools = get_tools_schema();
        let result = self.run_tool_loop(&tools, &mut on_token).await;
        if result.is_err() {
            self.messages.truncate(rollback_len);
        }
        result
    }

    async fn run_tool_loop<F>(
        &mut self,
        tools: &[Value],
        on_token: &mut F,
    ) -> Result<String, Box<dyn Error>>
    where
        F: FnMut(&str) -> io::Result<()>,
    {
        for _ in 0..MAX_TOOL_ROUNDS {
            let assistant_msg = self.stream_turn(tools, on_token).await?;
            let tool_calls = assistant_msg.tool_calls.as_deref().unwrap_or_default();

            if tool_calls.is_empty() {
                let reply = assistant_msg.content.clone();
                self.messages.push(assistant_msg);
                return Ok(reply);
            }

            let tool_messages = execute_tool_calls(tool_calls);
            self.messages.push(assistant_msg);
            self.messages.extend(tool_messages);
        }

        Err("exceeded maximum tool-call rounds without a final response".into())
    }

    async fn stream_turn<F>(
        &self,
        tools: &[Value],
        on_token: &mut F,
    ) -> Result<Message, Box<dyn Error>>
    where
        F: FnMut(&str) -> io::Result<()>,
    {
        let payload = ChatRequest {
            model: &self.model,
            messages: &self.messages,
            stream: true,
            think: false,
            tools,
        };

        let response = self
            .client
            .post(&self.url)
            .json(&payload)
            .send()
            .await?
            .error_for_status()?;

        read_chat_stream(response, on_token).await
    }
}
