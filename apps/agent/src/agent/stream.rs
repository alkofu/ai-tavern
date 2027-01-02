use crate::agent::tools::ToolCall;
use crate::agent::types::{ChatStreamChunk, Message};
use reqwest::Response;
use std::error::Error;
use std::io;

/// Accumulates streamed NDJSON chat chunks into a single assistant [`Message`].
#[derive(Default)]
struct ResponseAccumulator {
    content: String,
    tool_calls: Vec<ToolCall>,
}

impl ResponseAccumulator {
    /// Parses one NDJSON line, forwards any content via `on_token`, and records tool calls.
    ///
    /// Returns `Ok(true)` once the chunk marks the turn as finished (`"done": true`).
    fn process_line<F>(&mut self, raw_line: &str, on_token: &mut F) -> Result<bool, Box<dyn Error>>
    where
        F: FnMut(&str) -> io::Result<()>,
    {
        let line = raw_line.trim();
        if line.is_empty() {
            return Ok(false);
        }

        let chunk: ChatStreamChunk = serde_json::from_str(line)?;
        if let Some(msg) = chunk.message {
            if !msg.content.is_empty() {
                on_token(&msg.content)?;
                self.content.push_str(&msg.content);
            }
            if let Some(calls) = msg.tool_calls {
                self.tool_calls.extend(calls);
            }
        }

        Ok(chunk.done)
    }

    fn into_message(self) -> Message {
        Message::assistant(self.content, self.tool_calls)
    }
}

/// Reads an NDJSON `/api/chat` response stream until `"done": true`, invoking `on_token` for content.
///
/// # Errors
///
/// Returns an error if reading the response, decoding UTF-8, parsing JSON, or invoking `on_token`
/// fails, or if the stream ends before a final chunk.
pub async fn read_chat_stream<F>(
    mut response: Response,
    on_token: &mut F,
) -> Result<Message, Box<dyn Error>>
where
    F: FnMut(&str) -> io::Result<()>,
{
    let mut buffer = Vec::new();
    let mut accumulator = ResponseAccumulator::default();

    while let Some(chunk) = response.chunk().await? {
        buffer.extend_from_slice(&chunk);

        while let Some(newline_pos) = buffer.iter().position(|&b| b == b'\n') {
            let line = std::str::from_utf8(&buffer[..newline_pos])?;
            let done = accumulator.process_line(line, on_token)?;
            buffer.drain(..=newline_pos);

            if done {
                return Ok(accumulator.into_message());
            }
        }
    }

    let tail = std::str::from_utf8(&buffer)?;
    if accumulator.process_line(tail, on_token)? {
        return Ok(accumulator.into_message());
    }

    Err("chat stream ended before a final response".into())
}

#[cfg(test)]
#[path = "stream_tests.rs"]
mod stream_tests;
