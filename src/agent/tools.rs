pub mod current_time;
pub mod load_skill;

// src/tools.rs
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::agent::types::Message;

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

// Returns the schema for a given tool name.
#[must_use]
pub fn get_tools_schema() -> Vec<Value> {
    vec![
        current_time::current_time_tool_schema(),
        load_skill::load_skill_tool_schema(),
    ]
}

/// Dispatches a tool call by name and returns its string output.
#[must_use]
fn execute_tool(name: &str, arguments: &Value) -> String {
    match name {
        current_time::TOOL_NAME => current_time::execute().to_string(),
        load_skill::TOOL_NAME => load_skill::execute(arguments),
        other => format!("error: unknown tool `{other}`"),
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
