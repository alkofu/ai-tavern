pub mod timezone;

#[derive(Clone, Copy)]
pub struct Skill {
    pub name: &'static str,
    pub description: &'static str,
    pub instructions: &'static str,
}

pub static SKILLS: &[&Skill] = &[timezone::SKILL];

#[must_use]
pub fn find_skill(name: &str) -> Option<&'static Skill> {
    SKILLS.iter().find(|s| s.name == name).copied()
}
