use std::fmt::Display;

use serde_json::Value;

pub mod library;
pub mod meaning;
pub mod privacy;
pub mod reset;

pub const SETTINGS: &str = "Settings";
pub const SUBTITLE: &str = "Yours, for every repo. Repo settings live on Repos.";
pub const SEARCH_SETTINGS: &str = "Search settings";
pub const SOON: &str = "Soon";
pub const SETTINGS_FILE: &str = "~/.tako/settings.yaml";
pub const OPEN_FILE: &str = "Open file";
pub const CANT_READ_THE_FILE: &str = "tako can't read settings.yaml";
pub const ADD_YOUR_OWN: &str = "Add your own in ~/.tako/syntax-themes";
pub const IN_USE_NOW: &str = "In use now";
pub const COMMANDS: [(&str, &str); 2] = [
    ("$ tako", "a session in this folder"),
    ("$ tako attach", "an arm in its own CLI"),
];
pub const PRESS_A_KEY: &str = "Press a key with ⌘, ⌃, or ⌥.";
pub const PRESS_THE_KEYS: &str = "Press the keys…";
pub const RECORD_A_SHORTCUT: &str = "Record a shortcut…";
pub const PICK_ANOTHER_ONE: &str = "Pick another one.";
pub const OFF: &str = "Off";
pub const ON: &str = "On";
pub const SEARCH_FONTS: &str = "Search fonts";
pub const INSTALL: &str = "Install";
pub const INSTALLING: &str = "Installing…";
pub const INSTALLED: &str = "✓ Installed";
pub const NOT_IN_THE_APP: &str = "this tako doesn't run from tako.app";

const LONGEST_VALUE: usize = 40;

pub fn open_section(section: &str) -> String {
    format!("{SETTINGS}: {section}")
}

pub fn no_setting_matches(query: &str) -> String {
    format!("No setting matches \"{query}\".")
}

pub fn no_font_matches(query: &str) -> String {
    format!("No font matches \"{query}\".")
}

pub fn why_the_file_fails(line: Option<u64>, reason: &str) -> String {
    let why = place_and_reason(line, reason);
    format!(
        "{}. tako keeps your last good settings.",
        why.trim_end_matches('.')
    )
}

pub fn place_and_reason(line: Option<u64>, reason: &str) -> String {
    match line {
        Some(line) => format!("Line {line}: {reason}"),
        None => reason.to_string(),
    }
}

pub fn not_saved(reason: &str) -> String {
    format!("tako couldn't save this: {reason}")
}

pub fn not_installed(reason: &str) -> String {
    format!("tako couldn't install it: {reason}")
}

pub fn cant_read(value: &Value) -> String {
    let shown = shortened(value.to_string());
    format!("tako can't read {shown} in settings.yaml. Pick one here to fix it.")
}

pub fn not_on_this_mac(font: &str) -> String {
    let font = shortened(font.to_string());
    format!("\"{font}\" isn't on this Mac. Pick one here to fix it.")
}

pub fn no_such_theme(theme: &str) -> String {
    let theme = shortened(theme.to_string());
    format!("tako has no theme named \"{theme}\" for this. Pick one here to fix it.")
}

pub fn refused(why: &impl Display) -> String {
    format!("{why} {PICK_ANOTHER_ONE}")
}

fn shortened(text: String) -> String {
    if text.chars().count() <= LONGEST_VALUE {
        return text;
    }
    let start: String = text.chars().take(LONGEST_VALUE).collect();
    format!("{start}…")
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_broken_file_names_its_line() {
        assert_eq!(
            why_the_file_fails(Some(4), "a tab can't start a line"),
            "Line 4: a tab can't start a line. tako keeps your last good settings."
        );
        assert_eq!(
            why_the_file_fails(None, "Permission denied."),
            "Permission denied. tako keeps your last good settings."
        );
    }

    #[test]
    fn a_value_tako_cant_read_shows_as_the_file_has_it() {
        assert!(cant_read(&json!("sometimes")).starts_with("tako can't read \"sometimes\" in"));
        assert!(cant_read(&json!(3)).starts_with("tako can't read 3 in"));
        let long = cant_read(&json!("x".repeat(500)));
        assert!(long.contains('…') && long.chars().count() < 130, "{long}");
    }
}
