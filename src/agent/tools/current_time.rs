use jiff::ZonedDateTime;
use serde_json::{Value, json};

/// Unique tool identifier exposed to the model and matched during dispatch.
pub const TOOL_NAME: &str = "get_current_time";

/// Returns the tool definition sent in the request's `tools` array.
#[must_use]
pub fn current_time_tool_schema() -> Value {
    json!({
        "type": "function",
        "function": {
            "name": TOOL_NAME,
            "description": "Returns the current date and time in local time (with timezone) and UTC.",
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
pub fn execute() -> Value {
    let now = ZonedDateTime::now();
    let utc = now.timestamp();

    json!({
        "local": now.to_string(),
        "timezone": now.time_zone().iana_name().unwrap_or("unknown"),
        "utc": utc.to_string(),
        "unix_seconds": utc.as_second()
    })
}
