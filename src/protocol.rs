use std::error::Error;

use serde::{Deserialize, Serialize};

/// SSE event name for a streamed assistant token.
pub const EVENT_TOKEN: &str = "token";
/// SSE event name signaling that the turn completed successfully.
pub const EVENT_DONE: &str = "done";
/// SSE event name signaling that the agent turn failed after streaming started.
pub const EVENT_ERROR: &str = "error";

/// JSON request payload for `POST /chat`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatRequest {
    pub prompt: String,
}

/// JSON data payload emitted with [`EVENT_TOKEN`] SSE events.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenEvent {
    pub content: String,
}

/// JSON data payload emitted with [`EVENT_ERROR`] SSE events.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorEvent {
    pub error: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub causes: Vec<String>,
}

impl ErrorEvent {
    /// Captures an error and its full `.source()` chain for transport over SSE.
    #[must_use]
    pub fn from_error(err: &(dyn Error + 'static)) -> Self {
        let mut causes = Vec::new();
        let mut source = err.source();
        while let Some(cause) = source {
            causes.push(cause.to_string());
            source = cause.source();
        }
        Self {
            error: err.to_string(),
            causes,
        }
    }
}
