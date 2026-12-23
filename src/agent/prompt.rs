use crate::agent::skills::SKILLS;

const BASE_PROMPT: &str = "\
You are a concise home AI assistant.
The user's local time zone is America/New_York.
Use tools for live or external facts instead of guessing from memory.
Follow instructions returned by loaded skills accurately.";

#[allow(dead_code)]
#[must_use]
pub fn build_system_prompt() -> String {
    let catalog = &SKILLS
        .iter()
        .map(|s| format!("- `{}`: {}", s.name, s.description))
        .collect::<Vec<_>>()
        .join("\n");

    format!(
        "{}\n\n## Available Skills\n\
         Call `load_skill` with a skill name before acting when a task matches one below:\n{}",
        BASE_PROMPT.trim(),
        catalog
    )
}
