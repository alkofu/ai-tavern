use super::{
    TOOLS, ToolCall, ToolCallFunction, ToolOutcome, current_time, execute_tool, execute_tool_calls,
    get_tools_schema, load_skill,
};
use crate::agent::skills::SKILLS;
use serde_json::{Value, json};

fn parse_json(raw: &str) -> Value {
    match serde_json::from_str(raw) {
        Ok(value) => value,
        Err(err) => panic!("expected valid JSON, got {raw:?}: {err}"),
    }
}

fn assert_recoverable_error(outcome: ToolOutcome, expected_code: &str) -> (String, String) {
    match outcome {
        ToolOutcome::RecoverableError {
            code,
            message,
            hint,
        } => {
            assert_eq!(code, expected_code);
            (message, hint)
        }
        ToolOutcome::Ok(payload) => {
            panic!("expected recoverable error `{expected_code}`, got Ok({payload:?})")
        }
    }
}

#[test]
fn outcome_ok_returns_raw_payload() {
    let content = ToolOutcome::Ok(r#"{"value":42}"#.to_string()).into_tool_content();
    assert_eq!(content, r#"{"value":42}"#);
}

#[test]
fn outcome_recoverable_error_serializes_envelope() {
    let content = ToolOutcome::RecoverableError {
        code: "bad_input",
        message: "Something was wrong.".to_string(),
        hint: "Fix it.".to_string(),
    }
    .into_tool_content();

    let parsed = parse_json(&content);
    assert_eq!(
        parsed,
        json!({
            "ok": false,
            "error": "bad_input",
            "message": "Something was wrong.",
            "hint": "Fix it.",
        })
    );
}

#[test]
fn tools_schema_matches_registered_tools() {
    let schemas = get_tools_schema();
    assert_eq!(schemas.len(), TOOLS.len());

    let schema_names: Vec<&str> = schemas
        .iter()
        .filter_map(|schema| schema.pointer("/function/name").and_then(Value::as_str))
        .collect();
    let tool_names: Vec<&str> = TOOLS.iter().map(|tool| tool.name).collect();
    assert_eq!(schema_names, tool_names);
}

#[test]
fn execute_unknown_tool_lists_registered_tools() {
    let outcome = execute_tool("missing_tool", &json!({}));
    let (message, hint) = assert_recoverable_error(outcome, "unknown_tool");

    assert!(message.contains("missing_tool"));
    for tool in TOOLS {
        assert!(hint.contains(tool.name));
    }
}

#[test]
fn execute_current_time_returns_ok_json() {
    let ToolOutcome::Ok(payload) = execute_tool(current_time::TOOL_NAME, &Value::Null) else {
        panic!("expected current_time to succeed");
    };
    let parsed = parse_json(&payload);

    assert!(parsed.get("local").and_then(Value::as_str).is_some());
    assert!(parsed.get("timezone").and_then(Value::as_str).is_some());
    assert!(parsed.get("utc").and_then(Value::as_str).is_some());
    assert!(parsed.get("unix_seconds").and_then(Value::as_i64).is_some());
}

#[test]
fn execute_load_skill_returns_skill_instructions() {
    let Some(first_skill) = SKILLS.first() else {
        panic!("expected at least one registered skill");
    };

    let ToolOutcome::Ok(payload) =
        execute_tool(load_skill::TOOL_NAME, &json!({ "name": first_skill.name }))
    else {
        panic!("expected load_skill to succeed");
    };
    let parsed = parse_json(&payload);

    assert_eq!(
        parsed,
        json!({
            "skill": first_skill.name,
            "instructions": first_skill.instructions,
        })
    );
}

#[test]
fn execute_load_skill_rejects_non_object_arguments() {
    for args in [Value::Null, json!("time-in-timezones"), json!(["a"])] {
        let outcome = execute_tool(load_skill::TOOL_NAME, &args);
        assert_recoverable_error(outcome, "invalid_arguments");
    }
}

#[test]
fn execute_load_skill_rejects_missing_name() {
    let outcome = execute_tool(load_skill::TOOL_NAME, &json!({}));
    assert_recoverable_error(outcome, "missing_argument");
}

#[test]
fn execute_load_skill_rejects_non_string_name() {
    for args in [json!({ "name": 123 }), json!({ "name": null })] {
        let outcome = execute_tool(load_skill::TOOL_NAME, &args);
        assert_recoverable_error(outcome, "invalid_argument");
    }
}

#[test]
fn execute_load_skill_rejects_empty_or_whitespace_name() {
    for args in [json!({ "name": "" }), json!({ "name": "   " })] {
        let outcome = execute_tool(load_skill::TOOL_NAME, &args);
        assert_recoverable_error(outcome, "invalid_argument");
    }
}

#[test]
fn execute_load_skill_rejects_unknown_skill_with_available_names() {
    let outcome = execute_tool(load_skill::TOOL_NAME, &json!({ "name": "does-not-exist" }));
    let (message, hint) = assert_recoverable_error(outcome, "unknown_skill");

    assert!(message.contains("does-not-exist"));
    for skill in SKILLS {
        assert!(hint.contains(skill.name));
    }
}

#[test]
fn execute_tool_calls_preserves_order_for_mixed_batch() {
    let calls = vec![
        ToolCall {
            function: ToolCallFunction {
                name: current_time::TOOL_NAME.to_string(),
                arguments: json!({}),
            },
        },
        ToolCall {
            function: ToolCallFunction {
                name: "unknown".to_string(),
                arguments: json!({}),
            },
        },
        ToolCall {
            function: ToolCallFunction {
                name: load_skill::TOOL_NAME.to_string(),
                arguments: json!({}),
            },
        },
    ];

    let messages = execute_tool_calls(&calls);
    assert_eq!(messages.len(), 3);

    assert_eq!(messages[0].role, "tool");
    assert_eq!(
        messages[0].tool_name.as_deref(),
        Some(current_time::TOOL_NAME)
    );
    assert!(
        parse_json(&messages[0].content)
            .get("unix_seconds")
            .is_some()
    );

    assert_eq!(messages[1].role, "tool");
    assert_eq!(messages[1].tool_name.as_deref(), Some("unknown"));
    assert_eq!(parse_json(&messages[1].content)["ok"], json!(false));
    assert_eq!(
        parse_json(&messages[1].content)["error"],
        json!("unknown_tool")
    );

    assert_eq!(messages[2].role, "tool");
    assert_eq!(
        messages[2].tool_name.as_deref(),
        Some(load_skill::TOOL_NAME)
    );
    assert_eq!(parse_json(&messages[2].content)["ok"], json!(false));
    assert_eq!(
        parse_json(&messages[2].content)["error"],
        json!("missing_argument")
    );
}
