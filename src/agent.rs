use crate::args::Cli;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::io;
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
struct ChatStreamChunk {
    message: Option<Message>,
    done: bool,
}

fn process_ndjson_line<F>(
    raw_line: &str,
    on_token: &mut F,
    full_reply: &mut String,
) -> Result<bool, Box<dyn std::error::Error>>
where
    F: FnMut(&str) -> io::Result<()>,
{
    let line = raw_line.trim();
    if line.is_empty() {
        return Ok(false);
    }

    let parsed: ChatStreamChunk = serde_json::from_str(line)?;
    if let Some(msg) = parsed.message
        && !msg.content.is_empty()
    {
        on_token(&msg.content)?;
        full_reply.push_str(&msg.content);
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

    /// Appends `prompt`, invokes `on_token` for each streamed text chunk, and stores the full reply.
    pub async fn ask<F>(
        &mut self,
        prompt: &str,
        mut on_token: F,
    ) -> Result<String, Box<dyn std::error::Error>>
    where
        F: FnMut(&str) -> io::Result<()>,
    {
        self.messages.push(Message {
            role: "user".to_string(),
            content: prompt.to_string(),
        });

        match self.stream_turn(&mut on_token).await {
            Ok(reply) => {
                self.messages.push(Message {
                    role: "assistant".to_string(),
                    content: reply.clone(),
                });
                Ok(reply)
            }
            Err(err) => {
                self.messages.pop();
                Err(err)
            }
        }
    }

    async fn stream_turn<F>(&self, on_token: &mut F) -> Result<String, Box<dyn std::error::Error>>
    where
        F: FnMut(&str) -> io::Result<()>,
    {
        let payload = ChatRequest {
            model: &self.model,
            messages: &self.messages,
            stream: true,
            think: false,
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

        while let Some(chunk) = response.chunk().await? {
            buffer.extend_from_slice(&chunk);

            while let Some(newline_pos) = buffer.iter().position(|&b| b == b'\n') {
                let line_bytes: Vec<u8> = buffer.drain(..=newline_pos).collect();
                let line = std::str::from_utf8(&line_bytes)?;
                if process_ndjson_line(line, on_token, &mut full_reply)? {
                    return Ok(full_reply);
                }
            }
        }

        let tail = std::str::from_utf8(&buffer)?;
        process_ndjson_line(tail, on_token, &mut full_reply)?;

        Ok(full_reply)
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
        let mut cb = |tok: &str| {
            seen.push(tok.to_string());
            Ok(())
        };

        let done = process_ndjson_line("   \r\n", &mut cb, &mut reply).expect("valid blank line");
        assert!(!done);
        assert_eq!(seen, [] as [std::string::String; 0]);
        assert_eq!(reply, "");
    }

    #[test]
    fn accumulates_tokens_until_done() {
        let mut seen = Vec::new();
        let mut reply = String::new();
        let mut cb = |tok: &str| {
            seen.push(tok.to_string());
            Ok(())
        };

        let done_first = process_ndjson_line(
            r#"{"message":{"role":"assistant","content":"Hel"},"done":false}"#,
            &mut cb,
            &mut reply,
        )
        .expect("first chunk");
        assert!(!done_first);

        let done_second = process_ndjson_line(
            r#"{"message":{"role":"assistant","content":"lo!"},"done":false}"#,
            &mut cb,
            &mut reply,
        )
        .expect("second chunk");
        assert!(!done_second);

        let done_final = process_ndjson_line(
            r#"{"message":{"role":"assistant","content":""},"done":true}"#,
            &mut cb,
            &mut reply,
        )
        .expect("final chunk");
        assert!(done_final);
        assert_eq!(seen, vec!["Hel", "lo!"]);
        assert_eq!(reply, "Hello!");
    }

    #[test]
    fn handles_missing_message_field() {
        let mut reply = String::new();
        let mut cb = |_: &str| Ok(());

        let done = process_ndjson_line(r#"{"done":true}"#, &mut cb, &mut reply)
            .expect("chunk without message");
        assert!(done);
        assert_eq!(reply, "");
    }

    #[test]
    fn rejects_invalid_json() {
        let mut reply = String::new();
        let mut cb = |_: &str| Ok(());

        let err = process_ndjson_line("{not valid json", &mut cb, &mut reply);
        assert!(err.is_err());
    }

    #[test]
    fn propagates_callback_io_error() {
        let mut reply = String::new();
        let mut cb = |_: &str| Err(io::Error::new(io::ErrorKind::BrokenPipe, "stdout closed"));

        let err = process_ndjson_line(
            r#"{"message":{"role":"assistant","content":"hi"},"done":false}"#,
            &mut cb,
            &mut reply,
        )
        .expect_err("expected io error");

        let io_err = err.downcast_ref::<io::Error>().expect("io::Error source");
        assert_eq!(io_err.kind(), io::ErrorKind::BrokenPipe);
        assert_eq!(reply, "");
    }
}
