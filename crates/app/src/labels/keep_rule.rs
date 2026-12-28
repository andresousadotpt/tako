pub const KEEP_THIS_RULE: &str = "Keep this rule?";
pub const KEEP_IT: &str = "Keep it";
pub const NO: &str = "No";
pub const IN: &str = "in";
pub const OPEN_FILE: &str = "Open file";
pub const UNDO: &str = "Undo";
pub const TRY_AGAIN: &str = "Try again";
pub const COPY: &str = "Copy";
pub const COPY_KEYS: &str = "⌘C";
pub const KEEP_THIS: &str = "Keep this";
pub const HAS_A_SECRET: &str = "This line has a secret. Take it out, then keep it.";

pub fn kept_for(repo: &str) -> String {
    format!("Kept for {repo}.")
}
