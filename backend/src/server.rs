mod chat;
mod echo;
mod error;
mod greet;
mod health;
mod state;

use std::net::SocketAddr;
use std::sync::Arc;

use crate::agent::Agent;
use crate::server::{chat::chat, echo::echo, greet::greet, health::health, state::AppState};

use tokio::net::TcpListener;
use tokio::sync::Mutex;
use tokio::task::JoinHandle;
use tokio_util::sync::{CancellationToken, DropGuard};

use axum::{
    Router,
    routing::{get, post},
};

/// Handle to a running background HTTP server, used to trigger and await graceful shutdown.
pub struct ServerHandle {
    addr: SocketAddr,
    _guard: DropGuard,
    shutdown: CancellationToken,
    handle: JoinHandle<std::io::Result<()>>,
}

impl ServerHandle {
    /// Returns the socket address the server is listening on.
    #[must_use]
    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// Signals the server to shut down gracefully and waits for it to finish.
    ///
    /// # Errors
    ///
    /// Returns an error if the server task panicked or encountered an I/O error.
    pub async fn shutdown(self) -> Result<(), Box<dyn std::error::Error>> {
        self.shutdown.cancel();
        self.handle.await??;
        Ok(())
    }
}

/// Starts the HTTP server on `BIND_ADDR` (defaulting to `127.0.0.1:3000`) in the background.
///
/// Returns a [`ServerHandle`] immediately once the listener is bound so the caller can
/// continue running while the server handles requests.
///
/// # Errors
///
/// Returns an error if the configured listen address cannot be bound.
pub async fn start_server(agent: Agent) -> Result<ServerHandle, Box<dyn std::error::Error>> {
    let addr = std::env::var("BIND_ADDR").unwrap_or_else(|_| "127.0.0.1:3000".to_string());
    start_server_on(&addr, agent).await
}

async fn start_server_on(
    addr: &str,
    agent: Agent,
) -> Result<ServerHandle, Box<dyn std::error::Error>> {
    let listener = TcpListener::bind(addr).await?;
    let local_addr = listener.local_addr()?;

    let state = AppState {
        service_name: Arc::from("http-server"),
        agent: Arc::new(Mutex::new(agent)),
    };

    let app = Router::new()
        .route("/health", get(health))
        .route("/greet/{name}", get(greet))
        .route("/echo", post(echo))
        .route("/chat", post(chat))
        .with_state(state);

    let shutdown = CancellationToken::new();
    let server_shutdown = shutdown.clone();
    let guard = shutdown.clone().drop_guard();

    let handle = tokio::spawn(async move {
        axum::serve(listener, app)
            .with_graceful_shutdown(server_shutdown.cancelled_owned())
            .await
    });
    println!("Server listening on http://{local_addr}");

    Ok(ServerHandle {
        addr: local_addr,
        _guard: guard,
        shutdown,
        handle,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::args::Cli;
    use crate::protocol::{ChatRequest, EVENT_DONE, EVENT_ERROR, EVENT_TOKEN, TokenEvent};
    use serde_json::{Value, json};
    use std::io::{Read, Write};
    use std::net::TcpListener as StdTcpListener;
    use std::thread;

    fn test_agent(ollama_base_url: String) -> Agent {
        let cli = Cli {
            ollama_base_url,
            ollama_model: "mock-model".to_string(),
            serve_only: false,
        };
        Agent::new(&cli).expect("create test agent")
    }

    fn read_http_json_body(stream: &mut impl Read) -> Value {
        let mut buf = Vec::new();
        let mut chunk = [0u8; 4096];

        let header_end = loop {
            let n = stream.read(&mut chunk).expect("read request headers");
            assert!(n > 0, "unexpected EOF before end of HTTP headers");
            buf.extend_from_slice(&chunk[..n]);
            if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                break pos + 4;
            }
        };

        let headers = std::str::from_utf8(&buf[..header_end]).expect("utf8 headers");
        let content_length = headers
            .lines()
            .find_map(|line| {
                let (name, value) = line.split_once(':')?;
                name.eq_ignore_ascii_case("content-length")
                    .then(|| value.trim().parse::<usize>().expect("valid content-length"))
            })
            .expect("expected Content-Length header");

        let mut body = buf[header_end..].to_vec();
        while body.len() < content_length {
            let n = stream.read(&mut chunk).expect("read request body");
            assert!(n > 0, "unexpected EOF while reading HTTP body");
            body.extend_from_slice(&chunk[..n]);
        }
        body.truncate(content_length);

        serde_json::from_slice(&body).expect("parse request JSON")
    }

    fn spawn_mock_ollama_chunks(
        responses: Vec<Vec<Value>>,
    ) -> (String, thread::JoinHandle<Vec<Value>>) {
        let listener = StdTcpListener::bind("127.0.0.1:0").expect("bind mock ollama");
        let addr = listener.local_addr().expect("mock local addr");
        let base_url = format!("http://{addr}");

        let handle = thread::spawn(move || {
            let mut captured = Vec::with_capacity(responses.len());
            for chunks in responses {
                let (mut stream, _) = listener.accept().expect("accept request");
                let req_body = read_http_json_body(&mut stream);
                captured.push(req_body);

                let mut body = String::new();
                for chunk in chunks {
                    body.push_str(&serde_json::to_string(&chunk).expect("serialize mock chunk"));
                    body.push('\n');
                }
                let http_response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                stream
                    .write_all(http_response.as_bytes())
                    .expect("write mock response");
                stream.flush().expect("flush mock response");
            }
            captured
        });

        (base_url, handle)
    }

    fn parse_sse_events(raw: &str) -> Vec<(String, String)> {
        let mut events = Vec::new();
        for block in raw.split("\n\n") {
            let mut event_name = String::from("message");
            let mut data_lines = Vec::new();
            for line in block.lines() {
                if line.is_empty() || line.starts_with(':') {
                    continue;
                }
                let (field, value) = line.split_once(':').unwrap_or((line, ""));
                let value = value.strip_prefix(' ').unwrap_or(value);
                match field {
                    "event" => event_name = value.to_string(),
                    "data" => data_lines.push(value.to_string()),
                    _ => {}
                }
            }
            if !data_lines.is_empty() {
                events.push((event_name, data_lines.join("\n")));
            }
        }
        events
    }

    #[tokio::test]
    async fn start_server_runs_in_background_and_shuts_down()
    -> Result<(), Box<dyn std::error::Error>> {
        let agent = test_agent("http://127.0.0.1:1".to_string());
        let server = start_server_on("127.0.0.1:0", agent).await?;
        let url = format!("http://{}/health", server.addr());

        let response = reqwest::get(&url).await?;
        assert!(response.status().is_success());

        server.shutdown().await?;
        Ok(())
    }

    #[tokio::test]
    async fn chat_rejects_empty_prompt() -> Result<(), Box<dyn std::error::Error>> {
        let agent = test_agent("http://127.0.0.1:1".to_string());
        let server = start_server_on("127.0.0.1:0", agent).await?;
        let url = format!("http://{}/chat", server.addr());

        let response = reqwest::Client::new()
            .post(&url)
            .json(&ChatRequest {
                prompt: "   ".to_string(),
            })
            .send()
            .await?;

        assert_eq!(response.status(), reqwest::StatusCode::BAD_REQUEST);
        let body: Value = response.json().await?;
        assert_eq!(body["error"], json!("prompt must not be empty"));

        server.shutdown().await?;
        Ok(())
    }

    #[tokio::test]
    async fn chat_streams_tokens_and_preserves_conversation_state()
    -> Result<(), Box<dyn std::error::Error>> {
        let (mock_url, handle) = spawn_mock_ollama_chunks(vec![
            vec![
                json!({ "message": { "role": "assistant", "content": "Hel" }, "done": false }),
                json!({ "message": { "role": "assistant", "content": "lo!" }, "done": false }),
                json!({ "message": { "role": "assistant", "content": "" }, "done": true }),
            ],
            vec![json!({ "message": { "role": "assistant", "content": "Again!" }, "done": true })],
        ]);

        let server = start_server_on("127.0.0.1:0", test_agent(mock_url)).await?;
        let url = format!("http://{}/chat", server.addr());
        let client = reqwest::Client::new();

        let first = client
            .post(&url)
            .json(&ChatRequest {
                prompt: "Hi".to_string(),
            })
            .send()
            .await?;
        assert!(first.status().is_success());
        let content_type = first
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
            .to_string();
        assert!(
            content_type.starts_with("text/event-stream"),
            "unexpected content-type: {content_type}"
        );
        let first_events = parse_sse_events(&first.text().await?);
        assert_eq!(first_events.len(), 3);
        assert_eq!(first_events[0].0, EVENT_TOKEN);
        assert_eq!(
            serde_json::from_str::<TokenEvent>(&first_events[0].1)?,
            TokenEvent {
                content: "Hel".to_string()
            }
        );
        assert_eq!(first_events[1].0, EVENT_TOKEN);
        assert_eq!(
            serde_json::from_str::<TokenEvent>(&first_events[1].1)?,
            TokenEvent {
                content: "lo!".to_string()
            }
        );
        assert_eq!(first_events[2].0, EVENT_DONE);

        let second = client
            .post(&url)
            .json(&ChatRequest {
                prompt: "Say again".to_string(),
            })
            .send()
            .await?;
        assert!(second.status().is_success());
        let second_events = parse_sse_events(&second.text().await?);
        assert_eq!(second_events.len(), 2);
        assert_eq!(second_events[0].0, EVENT_TOKEN);
        assert_eq!(
            serde_json::from_str::<TokenEvent>(&second_events[0].1)?,
            TokenEvent {
                content: "Again!".to_string()
            }
        );
        assert_eq!(second_events[1].0, EVENT_DONE);

        server.shutdown().await?;
        let requests = handle.join().expect("mock ollama thread");
        assert_eq!(requests.len(), 2);

        let second_messages = requests[1]["messages"]
            .as_array()
            .expect("messages in second request");
        assert_eq!(second_messages.len(), 4);
        assert_eq!(second_messages[1]["content"], json!("Hi"));
        assert_eq!(second_messages[2]["content"], json!("Hello!"));
        assert_eq!(second_messages[3]["content"], json!("Say again"));

        Ok(())
    }

    #[tokio::test]
    async fn chat_emits_error_event_when_ollama_fails() -> Result<(), Box<dyn std::error::Error>> {
        let listener = StdTcpListener::bind("127.0.0.1:0").expect("bind mock ollama");
        let addr = listener.local_addr().expect("mock local addr");
        let mock_url = format!("http://{addr}");

        let handle = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept request");
            let _ = read_http_json_body(&mut stream);
            let resp = "HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
            stream.write_all(resp.as_bytes()).expect("write error");
            stream.flush().expect("flush error");
        });

        let server = start_server_on("127.0.0.1:0", test_agent(mock_url)).await?;
        let url = format!("http://{}/chat", server.addr());

        let response = reqwest::Client::new()
            .post(&url)
            .json(&ChatRequest {
                prompt: "Hello".to_string(),
            })
            .send()
            .await?;
        assert!(response.status().is_success());

        let events = parse_sse_events(&response.text().await?);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].0, EVENT_ERROR);
        let err_payload: Value = serde_json::from_str(&events[0].1)?;
        assert!(
            err_payload["error"]
                .as_str()
                .is_some_and(|msg| msg.contains("500")),
            "expected 500 status in error payload: {err_payload}"
        );

        server.shutdown().await?;
        handle.join().expect("mock ollama thread");
        Ok(())
    }
}
