use crate::agent::tools::{Tool, ToolOutcome};
use jiff::ZonedDateTime;
use serde_json::{Value, json};

/// Unique tool identifier exposed to the model and matched during dispatch.
pub const TOOL_NAME: &str = "get_current_time";

/// Registered tool definition for `get_current_time`.
pub const TOOL: &Tool = &Tool {
    name: TOOL_NAME,
    schema: current_time_tool_schema,
    execute,
};

/// Returns the tool definition sent in the request's `tools` array.
#[must_use]
pub fn current_time_tool_schema() -> Value {
    json!({
        "type": "function",
        "function": {
            "name": TOOL_NAME,
            "description": "Returns the current date and time in the user's local time (with timezone) and UTC. Always call this when asked for the current time, date, or day of the week. For any other city, country, or time zone, call `load_skill` with `time-in-timezones` first and alone.",
            "parameters": {
                "type": "object",
                "properties": {},
                "required": []
            }
        }
    })
}

/// Executes the current-time tool and returns structured time fields as JSON.
#[must_use]
pub fn execute(_args: &Value) -> ToolOutcome {
    let now = ZonedDateTime::now();
    let utc = now.timestamp();

    ToolOutcome::Ok(
        json!({
            "local": now.to_string(),
            "timezone": now.time_zone().iana_name().unwrap_or("unknown"),
            "utc": utc.to_string(),
            "unix_seconds": utc.as_second()
        })
        .to_string(),
    )
}
