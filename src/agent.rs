use crate::args::Cli;
use crate::tools::current_time::current_time_tool_schema;
use crate::tools::execute_tool;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io;
use std::time::Duration;

const MAX_TOOL_ROUNDS: usize = 5;

#[derive(Serialize)]
struct ChatRequest<'a> {
    model: &'a str,
    messages: &'a [Message],
    stream: bool,
    think: bool,
    #[serde(skip_serializing_if = "<[Value]>::is_empty")]
    tools: &'a [Value],
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct Message {
    role: String,
    #[serde(default)]
    content: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_calls: Option<Vec<ToolCall>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolCall {
    pub function: ToolCallFunction,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolCallFunction {
    pub name: String,
    #[serde(default)]
    pub arguments: Value,
}

#[derive(Deserialize)]
struct ChatStreamChunk {
    message: Option<Message>,
    done: bool,
}

fn process_ndjson_line<F>(
    raw_line: &str,
    on_token: &mut F,
    full_reply: &mut String,
    tool_calls: &mut Vec<ToolCall>,
) -> Result<bool, Box<dyn std::error::Error>>
where
    F: FnMut(&str) -> io::Result<()>,
{
    let line = raw_line.trim();
    if line.is_empty() {
        return Ok(false);
    }

    let parsed: ChatStreamChunk = serde_json::from_str(line)?;
    if let Some(msg) = parsed.message {
        if !msg.content.is_empty() {
            on_token(&msg.content)?;
            full_reply.push_str(&msg.content);
        }
        if let Some(calls) = msg.tool_calls {
            tool_calls.extend(calls);
        }
    }

    Ok(parsed.done)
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
    ///
    /// # Errors
    ///
    /// Returns an error if the HTTP client cannot be configured.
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

    /// Appends `prompt`, executes any requested tools, invokes `on_token`, and stores the turn.
    ///
    /// # Errors
    ///
    /// Returns an error if a request to the Ollama API fails or if the response cannot be parsed.
    pub async fn ask<F>(
        &mut self,
        prompt: &str,
        mut on_token: F,
    ) -> Result<String, Box<dyn std::error::Error>>
    where
        F: FnMut(&str) -> io::Result<()>,
    {
        let rollback_len = self.messages.len();
        self.messages.push(Message {
            role: "user".to_string(),
            content: prompt.to_string(),
            tool_calls: None,
            tool_name: None,
        });

        let tools = [current_time_tool_schema()];

        for _ in 0..MAX_TOOL_ROUNDS {
            let assistant_msg = match self.stream_turn(&tools, &mut on_token).await {
                Ok(msg) => msg,
                Err(err) => {
                    self.messages.truncate(rollback_len);
                    return Err(err);
                }
            };

            let pending_calls = assistant_msg.tool_calls.clone().unwrap_or_default();
            self.messages.push(assistant_msg.clone());

            if pending_calls.is_empty() {
                return Ok(assistant_msg.content);
            }

            for call in pending_calls {
                let output = execute_tool(&call.function.name, &call.function.arguments);
                self.messages.push(Message {
                    role: "tool".to_string(),
                    content: output,
                    tool_calls: None,
                    tool_name: Some(call.function.name),
                });
            }
        }

        self.messages.truncate(rollback_len);
        Err("exceeded maximum tool-call rounds without a final response".into())
    }

    async fn stream_turn<F>(
        &self,
        tools: &[Value],
        on_token: &mut F,
    ) -> Result<Message, Box<dyn std::error::Error>>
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

        let mut response = self
            .client
            .post(&self.url)
            .json(&payload)
            .send()
            .await?
            .error_for_status()?;

        let mut buffer: Vec<u8> = Vec::new();
        let mut full_reply = String::new();
        let mut tool_calls: Vec<ToolCall> = Vec::new();

        while let Some(chunk) = response.chunk().await? {
            buffer.extend_from_slice(&chunk);

            while let Some(newline_pos) = buffer.iter().position(|&b| b == b'\n') {
                let line_bytes: Vec<u8> = buffer.drain(..=newline_pos).collect();
                let line = std::str::from_utf8(&line_bytes)?;
                if process_ndjson_line(line, on_token, &mut full_reply, &mut tool_calls)? {
                    return Ok(Message {
                        role: "assistant".to_string(),
                        content: full_reply,
                        tool_calls: (!tool_calls.is_empty()).then_some(tool_calls),
                        tool_name: None,
                    });
                }
            }
        }

        let tail = std::str::from_utf8(&buffer)?;
        process_ndjson_line(tail, on_token, &mut full_reply, &mut tool_calls)?;

        Ok(Message {
            role: "assistant".to_string(),
            content: full_reply,
            tool_calls: (!tool_calls.is_empty()).then_some(tool_calls),
            tool_name: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::process_ndjson_line;
    use std::io;

    #[test]
    fn skips_blank_lines() {
        let mut seen = Vec::new();
        let mut reply = String::new();
        let mut calls = Vec::new();
        let mut cb = |tok: &str| {
            seen.push(tok.to_string());
            Ok(())
        };

        let done = process_ndjson_line("   \r\n", &mut cb, &mut reply, &mut calls)
            .expect("valid blank line");
        assert!(!done);
        assert_eq!(seen, [] as [std::string::String; 0]);
        assert_eq!(reply, "");
        assert!(calls.is_empty());
    }

    #[test]
    fn accumulates_tokens_until_done() {
        let mut seen = Vec::new();
        let mut reply = String::new();
        let mut calls = Vec::new();
        let mut cb = |tok: &str| {
            seen.push(tok.to_string());
            Ok(())
        };

        let done_first = process_ndjson_line(
            r#"{"message":{"role":"assistant","content":"Hel"},"done":false}"#,
            &mut cb,
            &mut reply,
            &mut calls,
        )
        .expect("first chunk");
        assert!(!done_first);

        let done_second = process_ndjson_line(
            r#"{"message":{"role":"assistant","content":"lo!"},"done":false}"#,
            &mut cb,
            &mut reply,
            &mut calls,
        )
        .expect("second chunk");
        assert!(!done_second);

        let done_final = process_ndjson_line(
            r#"{"message":{"role":"assistant","content":""},"done":true}"#,
            &mut cb,
            &mut reply,
            &mut calls,
        )
        .expect("final chunk");
        assert!(done_final);
        assert_eq!(seen, vec!["Hel", "lo!"]);
        assert_eq!(reply, "Hello!");
        assert!(calls.is_empty());
    }

    #[test]
    fn accumulates_tool_calls() {
        let mut reply = String::new();
        let mut calls = Vec::new();
        let mut cb = |_: &str| Ok(());

        let done = process_ndjson_line(
            r#"{"message":{"role":"assistant","content":"","tool_calls":[{"function":{"name":"current_time","arguments":{}}}]},"done":false}"#,
            &mut cb,
            &mut reply,
            &mut calls,
        )
        .expect("tool call chunk");

        assert!(!done);
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].function.name, "current_time");
    }

    #[test]
    fn handles_missing_message_field() {
        let mut reply = String::new();
        let mut calls = Vec::new();
        let mut cb = |_: &str| Ok(());

        let done = process_ndjson_line(r#"{"done":true}"#, &mut cb, &mut reply, &mut calls)
            .expect("chunk without message");
        assert!(done);
        assert_eq!(reply, "");
        assert!(calls.is_empty());
    }

    #[test]
    fn rejects_invalid_json() {
        let mut reply = String::new();
        let mut calls = Vec::new();
        let mut cb = |_: &str| Ok(());

        let err = process_ndjson_line("{not valid json", &mut cb, &mut reply, &mut calls);
        assert!(err.is_err());
    }

    #[test]
    fn propagates_callback_io_error() {
        let mut reply = String::new();
        let mut calls = Vec::new();
        let mut cb = |_: &str| Err(io::Error::new(io::ErrorKind::BrokenPipe, "stdout closed"));

        let err = process_ndjson_line(
            r#"{"message":{"role":"assistant","content":"hi"},"done":false}"#,
            &mut cb,
            &mut reply,
            &mut calls,
        )
        .expect_err("expected io error");

        let io_err = err.downcast_ref::<io::Error>().expect("io::Error source");
        assert_eq!(io_err.kind(), io::ErrorKind::BrokenPipe);
        assert_eq!(reply, "");
    }
}
