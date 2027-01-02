use crate::protocol::{ChatRequest, EVENT_DONE, EVENT_ERROR, EVENT_TOKEN, ErrorEvent, TokenEvent};
use reqwest::{Client, Response};
use serde::Deserialize;
use std::error::Error;
use std::fmt;
use std::io::{self, Write};
use std::net::SocketAddr;
use std::time::Duration;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug)]
struct ServerChatError(ErrorEvent);

impl fmt::Display for ServerChatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0.error)?;
        for cause in &self.0.causes {
            write!(f, "\n  caused by: {cause}")?;
        }
        Ok(())
    }
}

impl Error for ServerChatError {}

#[derive(Deserialize)]
struct ApiErrorBody {
    error: String,
}

#[derive(Default)]
struct SseParser {
    event: Option<String>,
    data: Vec<String>,
}

impl SseParser {
    fn process_line<F>(&mut self, raw_line: &str, on_token: &mut F) -> Result<bool, Box<dyn Error>>
    where
        F: FnMut(&str) -> io::Result<()>,
    {
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        if line.is_empty() {
            return self.dispatch(on_token);
        }
        if line.starts_with(':') {
            return Ok(false);
        }

        let (field, value) = line.split_once(':').unwrap_or((line, ""));
        let value = value.strip_prefix(' ').unwrap_or(value);
        match field {
            "event" => self.event = Some(value.to_string()),
            "data" => self.data.push(value.to_string()),
            _ => {}
        }

        Ok(false)
    }

    fn dispatch<F>(&mut self, on_token: &mut F) -> Result<bool, Box<dyn Error>>
    where
        F: FnMut(&str) -> io::Result<()>,
    {
        if self.event.is_none() && self.data.is_empty() {
            return Ok(false);
        }

        let event = self.event.take().unwrap_or_else(|| "message".to_string());
        let data = std::mem::take(&mut self.data).join("\n");

        match event.as_str() {
            EVENT_TOKEN => {
                let payload: TokenEvent = serde_json::from_str(&data)?;
                on_token(&payload.content)?;
                Ok(false)
            }
            EVENT_DONE => Ok(true),
            EVENT_ERROR => {
                let payload: ErrorEvent = serde_json::from_str(&data)?;
                Err(Box::new(ServerChatError(payload)))
            }
            _ => Ok(false),
        }
    }
}

async fn read_sse_stream<F>(mut response: Response, on_token: &mut F) -> Result<(), Box<dyn Error>>
where
    F: FnMut(&str) -> io::Result<()>,
{
    let mut buffer = Vec::new();
    let mut parser = SseParser::default();

    while let Some(chunk) = response.chunk().await? {
        buffer.extend_from_slice(&chunk);

        while let Some(newline_pos) = buffer.iter().position(|&b| b == b'\n') {
            let line = std::str::from_utf8(&buffer[..newline_pos])?;
            let done = parser.process_line(line, on_token)?;
            buffer.drain(..=newline_pos);

            if done {
                return Ok(());
            }
        }
    }

    let tail = std::str::from_utf8(&buffer)?;
    if !tail.is_empty() && parser.process_line(tail, on_token)? {
        return Ok(());
    }
    if parser.dispatch(on_token)? {
        return Ok(());
    }

    Err("chat SSE stream ended before completion".into())
}

fn server_base_url(addr: SocketAddr) -> String {
    let connect_addr = if addr.ip().is_unspecified() {
        match addr {
            SocketAddr::V4(v4) => SocketAddr::from(([127, 0, 0, 1], v4.port())),
            SocketAddr::V6(v6) => SocketAddr::from(([0, 0, 0, 0, 0, 0, 0, 1], v6.port())),
        }
    } else {
        addr
    };
    format!("http://{connect_addr}")
}

fn print_error_chain(err: &(dyn Error + 'static)) {
    eprintln!("error: {err}");
    let mut source = err.source();
    while let Some(cause) = source {
        eprintln!("  caused by: {cause}");
        source = cause.source();
    }
    eprintln!();
}

async fn ask_and_print(
    client: &Client,
    chat_url: &str,
    prompt: &str,
) -> Result<(), Box<dyn Error>> {
    let response = client
        .post(chat_url)
        .json(&ChatRequest {
            prompt: prompt.to_string(),
        })
        .send()
        .await?;

    if !response.status().is_success() {
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        let message = serde_json::from_str::<ApiErrorBody>(&body).map_or_else(
            |_| {
                if body.trim().is_empty() {
                    format!("server returned {status}")
                } else {
                    format!("server returned {status}: {}", body.trim())
                }
            },
            |payload| payload.error,
        );
        return Err(message.into());
    }

    let mut stdout = io::stdout();
    let mut on_token = |token: &str| {
        write!(stdout, "{token}")?;
        stdout.flush()
    };
    read_sse_stream(response, &mut on_token).await?;
    writeln!(stdout)?;
    writeln!(stdout)?;
    Ok(())
}

/// Runs the interactive CLI loop against the server listening on `server_addr`.
///
/// # Errors
///
/// Returns an error if the HTTP client cannot be built or if reading from stdin
/// or writing to stdout fails.
pub async fn run(server_addr: SocketAddr) -> Result<(), Box<dyn Error>> {
    let chat_url = format!("{}/chat", server_base_url(server_addr));
    let client = Client::builder().connect_timeout(CONNECT_TIMEOUT).build()?;
    let stdin = io::stdin();
    let mut line = String::new();

    loop {
        print!("> ");
        io::stdout().flush()?;

        line.clear();
        if stdin.read_line(&mut line)? == 0 {
            break;
        }

        let prompt = line.trim();
        if prompt.is_empty() {
            continue;
        }
        if matches!(prompt, "exit" | "quit") {
            break;
        }

        if let Err(err) = ask_and_print(&client, &chat_url, prompt).await {
            println!();
            print_error_chain(err.as_ref());
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{Ipv4Addr, Ipv6Addr};

    #[test]
    fn server_base_url_normalizes_unspecified_addresses() {
        assert_eq!(
            server_base_url(SocketAddr::from((Ipv4Addr::UNSPECIFIED, 3000))),
            "http://127.0.0.1:3000"
        );
        assert_eq!(
            server_base_url(SocketAddr::from((Ipv6Addr::UNSPECIFIED, 3000))),
            "http://[::1]:3000"
        );
        assert_eq!(
            server_base_url(SocketAddr::from((Ipv4Addr::LOCALHOST, 8080))),
            "http://127.0.0.1:8080"
        );
    }

    #[test]
    fn sse_parser_streams_tokens_until_done() {
        let mut parser = SseParser::default();
        let mut seen = Vec::new();
        let mut cb = |tok: &str| {
            seen.push(tok.to_string());
            Ok(())
        };

        let lines = [
            ": keep-alive",
            "event: token\r",
            "data: {\"content\":\"Hel\"}\r",
            "\r",
            "event: token",
            "data: {\"content\":\"lo!\"}",
            "",
            "event: done",
            "data: {}",
            "",
        ];

        let mut done = false;
        for line in lines {
            if parser.process_line(line, &mut cb).expect("valid sse line") {
                done = true;
                break;
            }
        }

        assert!(done);
        assert_eq!(seen, vec!["Hel", "lo!"]);
    }

    #[test]
    fn sse_parser_returns_server_error_with_causes() {
        let mut parser = SseParser::default();
        let mut cb = |_: &str| Ok(());

        assert!(!parser.process_line("event: error", &mut cb).expect("event"));
        assert!(
            !parser
                .process_line(
                    r#"data: {"error":"request failed","causes":["connection refused"]}"#,
                    &mut cb,
                )
                .expect("data")
        );

        let err = parser
            .process_line("", &mut cb)
            .expect_err("expected error");
        let rendered = err.to_string();
        assert!(rendered.contains("request failed"));
        assert!(rendered.contains("caused by: connection refused"));
    }

    #[test]
    fn sse_parser_ignores_unknown_events() {
        let mut parser = SseParser::default();
        let mut cb = |_: &str| Ok(());

        for line in ["event: ping", "data: {}", ""] {
            assert!(
                !parser
                    .process_line(line, &mut cb)
                    .expect("unknown event ignored")
            );
        }
    }
}
