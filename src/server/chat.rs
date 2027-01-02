use std::convert::Infallible;
use std::io;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use axum::{
    Json,
    extract::State,
    response::sse::{Event, KeepAlive, Sse},
};
use futures_core::Stream;
use serde::Serialize;
use tokio::sync::mpsc::{self, UnboundedReceiver};

use crate::protocol::{ChatRequest, EVENT_DONE, EVENT_ERROR, EVENT_TOKEN, ErrorEvent, TokenEvent};
use crate::server::{error::ApiError, state::AppState};

struct UnboundedReceiverStream<T>(UnboundedReceiver<T>);

impl<T> Stream for UnboundedReceiverStream<T> {
    type Item = T;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        self.0.poll_recv(cx)
    }
}

fn sse_json_event<T: Serialize>(event_name: &str, payload: &T) -> Event {
    let data = serde_json::to_string(payload).unwrap_or_else(|_| "{}".to_string());
    Event::default().event(event_name).data(data)
}

/// Handles `POST /chat`, running the agent turn and streaming tokens back as SSE.
///
/// # Errors
///
/// Returns [`ApiError::EmptyPrompt`] if `prompt` is empty or whitespace-only.
pub async fn chat(
    State(state): State<AppState>,
    Json(payload): Json<ChatRequest>,
) -> Result<Sse<impl Stream<Item = Result<Event, Infallible>>>, ApiError> {
    if payload.prompt.trim().is_empty() {
        return Err(ApiError::EmptyPrompt);
    }

    let (tx, rx) = mpsc::unbounded_channel();
    let agent = Arc::clone(&state.agent);
    let prompt = payload.prompt;

    tokio::spawn(async move {
        let mut agent = agent.lock_owned().await;
        if tx.is_closed() {
            return;
        }

        let tx_tokens = tx.clone();
        let result = agent
            .ask(&prompt, move |token| {
                let event = sse_json_event(
                    EVENT_TOKEN,
                    &TokenEvent {
                        content: token.to_string(),
                    },
                );
                tx_tokens
                    .send(Ok(event))
                    .map_err(|_| io::Error::new(io::ErrorKind::BrokenPipe, "client disconnected"))
            })
            .await;

        let final_event = match result {
            Ok(_) => Event::default().event(EVENT_DONE).data("{}"),
            Err(err) => sse_json_event(EVENT_ERROR, &ErrorEvent::from_error(err.as_ref())),
        };
        let _ = tx.send(Ok(final_event));
    });

    Ok(Sse::new(UnboundedReceiverStream(rx)).keep_alive(KeepAlive::default()))
}
