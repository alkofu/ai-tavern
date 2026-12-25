pub mod current_time;
pub mod load_skill;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::agent::types::Message;

/// Static definition of a tool registered with the agent.
#[derive(Clone, Copy)]
pub struct Tool {
    pub name: &'static str,
    pub schema: fn() -> Value,
    pub execute: fn(&Value) -> ToolOutcome,
}

/// All tools exposed to the model and available during dispatch.
pub static TOOLS: &[&Tool] = &[current_time::TOOL, load_skill::TOOL];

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

#[derive(Debug)]
pub enum ToolOutcome {
    Ok(String),
    RecoverableError {
        code: &'static str,
        message: String,
        hint: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolEvent {
    pub name: String,
    pub args: Value,
}

impl ToolOutcome {
    #[must_use]
    pub fn into_tool_content(self) -> String {
        match self {
            Self::Ok(payload) => payload,
            Self::RecoverableError {
                code,
                message,
                hint,
            } => json!({
                "ok": false,
                "error": code,
                "message": message,
                "hint": hint,
            })
            .to_string(),
        }
    }
}

/// Returns tool definitions for all registered tools.
#[must_use]
pub fn get_tools_schema() -> Vec<Value> {
    TOOLS.iter().map(|tool| (tool.schema)()).collect()
}

#[must_use]
pub fn find_tool(name: &str) -> Option<&'static Tool> {
    TOOLS.iter().find(|tool| tool.name == name).copied()
}

/// Dispatches a tool call by name and returns its [`ToolOutcome`].
#[must_use]
fn execute_tool(name: &str, arguments: &Value) -> ToolOutcome {
    if let Some(tool) = find_tool(name) {
        return (tool.execute)(arguments);
    }

    let available: Vec<&str> = TOOLS.iter().map(|tool| tool.name).collect();
    ToolOutcome::RecoverableError {
        code: "unknown_tool",
        message: format!("Tool `{name}` is not registered."),
        hint: format!("Use one of: {}.", available.join(", ")),
    }
}

/// Executes a list of tool calls and returns their outputs as tool messages.
#[must_use]
pub fn execute_tool_calls(tool_calls: &[ToolCall]) -> Vec<Message> {
    tool_calls
        .iter()
        .map(|call| {
            let output = execute_tool(&call.function.name, &call.function.arguments);
            Message::tool(&call.function.name, output)
        })
        .collect()
}

#[cfg(test)]
#[path = "tools_tests.rs"]
mod tools_tests;
