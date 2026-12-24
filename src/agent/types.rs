use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::agent::tools::{ToolCall, ToolOutcome};

#[derive(Serialize)]
pub struct ChatRequest<'a> {
    pub model: &'a str,
    pub messages: &'a [Message],
    pub stream: bool,
    pub think: bool,
    #[serde(skip_serializing_if = "<[Value]>::is_empty")]
    pub tools: &'a [Value],
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Message {
    pub role: String,
    #[serde(default)]
    pub content: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_calls: Option<Vec<ToolCall>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_name: Option<String>,
}

impl Message {
    #[must_use]
    pub fn system(content: &str) -> Self {
        Self {
            role: "system".to_string(),
            content: content.to_string(),
            tool_calls: None,
            tool_name: None,
        }
    }

    #[must_use]
    pub fn user(content: &str) -> Self {
        Self {
            role: "user".to_string(),
            content: content.to_string(),
            tool_calls: None,
            tool_name: None,
        }
    }

    #[must_use]
    pub fn assistant(content: String, tool_calls: Vec<ToolCall>) -> Self {
        Self {
            role: "assistant".to_string(),
            content,
            tool_calls: (!tool_calls.is_empty()).then_some(tool_calls),
            tool_name: None,
        }
    }

    #[must_use]
    pub fn tool(tool_name: &str, tool_outcome: ToolOutcome) -> Self {
        Self {
            role: "tool".to_string(),
            content: tool_outcome.into_tool_content(),
            tool_calls: None,
            tool_name: Some(tool_name.to_string()),
        }
    }
}

#[derive(Deserialize)]
pub struct ChatStreamChunk {
    pub message: Option<Message>,
    pub done: bool,
}
