use serde_json::{Value, json};

use crate::agent::skills::{SKILLS, find_skill};
use crate::agent::tools::{Tool, ToolOutcome};

pub const TOOL_NAME: &str = "load_skill";

/// Registered tool definition for `load_skill`.
pub const TOOL: &Tool = &Tool {
    name: TOOL_NAME,
    schema: load_skill_tool_schema,
    execute,
};

#[must_use]
pub fn load_skill_tool_schema() -> Value {
    let names: Vec<&str> = SKILLS.iter().map(|s| s.name).collect();

    json!({
        "type": "function",
        "function": {
            "name": TOOL_NAME,
            "description": "Load full step-by-step instructions for an available skill into the conversation.",
            "parameters": {
                "type": "object",
                "properties": {
                    "name": {
                        "type": "string",
                        "enum": names,
                        "description": "Exact name of the skill from Available Skills."
                    }
                },
                "required": ["name"]
            }
        }
    })
}

#[must_use]
pub fn execute(args: &Value) -> ToolOutcome {
    if !args.is_object() {
        return ToolOutcome::RecoverableError {
            code: "invalid_arguments",
            message: "Tool arguments must be a JSON object.".to_string(),
            hint: "Pass {\"name\": \"<skill-name>\"}.".to_string(),
        };
    }

    let Some(name_value) = args.get("name") else {
        return ToolOutcome::RecoverableError {
            code: "missing_argument",
            message: "Missing required argument `name`.".to_string(),
            hint: "Pass {\"name\": \"<skill-name>\"}.".to_string(),
        };
    };

    let Some(name) = name_value.as_str() else {
        return ToolOutcome::RecoverableError {
            code: "invalid_argument",
            message: "Argument `name` must be a string.".to_string(),
            hint: "Pass {\"name\": \"<skill-name>\"}.".to_string(),
        };
    };

    if name.trim().is_empty() {
        return ToolOutcome::RecoverableError {
            code: "invalid_argument",
            message: "Argument `name` must not be empty.".to_string(),
            hint: "Pass {\"name\": \"<skill-name>\"}.".to_string(),
        };
    }

    if let Some(skill) = find_skill(name) {
        ToolOutcome::Ok(
            json!({
                "skill": skill.name,
                "instructions": skill.instructions
            })
            .to_string(),
        )
    } else {
        let valid: Vec<&str> = SKILLS.iter().map(|s| s.name).collect();
        ToolOutcome::RecoverableError {
            code: "unknown_skill",
            message: format!("Skill `{name}` is not registered."),
            hint: format!("Use one of: {}.", valid.join(", ")),
        }
    }
}
