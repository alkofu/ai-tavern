pub mod current_time;

// src/tools.rs
use serde_json::Value;

/// Dispatches a tool call by name and returns its string output.
#[must_use]
pub fn execute_tool(name: &str, _arguments: &Value) -> String {
    match name {
        current_time::TOOL_NAME => current_time::execute().to_string(),
        other => format!("error: unknown tool `{other}`"),
    }
}
