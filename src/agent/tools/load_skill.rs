use serde_json::{Value, json};

use crate::agent::skills::{SKILLS, find_skill};

pub const TOOL_NAME: &str = "load_skill";

#[must_use]
pub fn load_skill_tool_schema() -> Value {
    let names: Vec<&str> = SKILLS.iter().map(|s| s.name).collect();

    json!({
        "type": "function",
        "function": {
            "name": "load_skill",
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
pub fn execute(args: &Value) -> String {
    let Some(name) = args.get("name").and_then(Value::as_str) else {
        return json!({
            "error": "missing_argument",
            "hint": "Pass {\"name\": \"<skill-name>\"}."
        })
        .to_string();
    };

    if let Some(skill) = find_skill(name) {
        json!({
            "skill": skill.name,
            "instructions": skill.instructions
        })
        .to_string()
    } else {
        let valid: Vec<&str> = SKILLS.iter().map(|s| s.name).collect();
        json!({
            "error": "unknown_skill",
            "available_skills": valid
        })
        .to_string()
    }
}
