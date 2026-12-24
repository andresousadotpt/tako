use crate::editor::formatter::Formatter;
use crate::editor::language_server::labels::grouped;

pub const FINDING_FIXES: &str = "Finding quick fixes…";
pub const NO_FIXES_HERE: &str = "No quick fixes here";
pub const DIDNT_APPLY_THE_FIX: &str = "tako didn't apply this fix";
pub const CHANGED_WHILE_THE_FIX_WAS_MADE: &str =
    "The file changed while the fix was made. Press ⌘. to try again.";
pub const THE_FILE_CHANGED: &str = "the file changed in the meantime";
pub const ALREADY_FORMATTED: &str = "Already formatted";
pub const FORMATTING: &str = "Formatting…";
pub const ORGANIZED_THE_IMPORTS: &str = "Organized the imports · ⌘Z undoes it";
pub const ALREADY_ORGANIZED: &str = "Already organized";

pub fn formatted(lines: usize) -> String {
    let lines = match lines {
        1 => "1 line".to_string(),
        lines => format!("{} lines", grouped(lines)),
    };
    format!("Formatted {lines} · ⌘Z undoes it")
}

pub fn cant_format(file: &str, why: &str) -> String {
    format!("tako can't format {file}: {}", why.trim_end_matches('.'))
}

pub fn cant_organize_the_imports(why: &str) -> String {
    let why = why.trim_end_matches('.');
    format!("tako can't organize the imports: {why}")
}

pub fn format_in_the_terminal(formatter: Formatter) -> String {
    format!("{}. Format in the terminal.", formatter.this_repo_uses_it())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_status_line_says_what_format_did() {
        assert_eq!(formatted(1), "Formatted 1 line · ⌘Z undoes it");
        assert_eq!(formatted(1_204), "Formatted 1,204 lines · ⌘Z undoes it");
        assert_eq!(
            cant_format("retry.rs", "rust-analyzer didn't answer in time."),
            "tako can't format retry.rs: rust-analyzer didn't answer in time"
        );
        assert_eq!(
            format_in_the_terminal(Formatter::Prettier),
            "This repo uses Prettier. Format in the terminal."
        );
    }
}
