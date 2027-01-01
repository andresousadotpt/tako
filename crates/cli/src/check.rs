use std::ffi::OsString;

use tako_protocol::storage::{FileCheckResult, FileError};

use crate::Cli;
use crate::connect::{connect, say_hello};
use crate::failure::Failure;
use crate::open::absolute_folders;

pub fn check(cli: &mut Cli, folders: Vec<OsString>) -> Result<(), Failure> {
    let folders = absolute_folders(&cli.current_folder, &folders)?;
    let client = connect(cli)?;
    say_hello(&client)?;
    let found = client.check_files(folders)?;
    for error in &found.errors {
        writeln!(cli.output, "{}", problem(error, "error"))?;
    }
    for warning in &found.warnings {
        writeln!(cli.output, "{}", problem(warning, "warning"))?;
    }
    if found.errors.is_empty() {
        writeln!(cli.output, "{}", summary(&found))?;
        Ok(())
    } else {
        Err(Failure::new(summary(&found)))
    }
}

pub fn problem(error: &FileError, kind: &str) -> String {
    let place = match (error.line, error.column) {
        (Some(line), Some(column)) => format!(":{line}:{column}"),
        (Some(line), None) => format!(":{line}"),
        _ => String::new(),
    };
    without_control_codes(&format!(
        "{}{place}: {kind}: {}",
        error.path.display(),
        error.message
    ))
}

pub fn without_control_codes(text: &str) -> String {
    text.chars()
        .map(|char| match char {
            '\n' => char.to_string(),
            _ if char.is_control() => char.escape_default().to_string(),
            _ => char.to_string(),
        })
        .collect()
}

fn summary(found: &FileCheckResult) -> String {
    let files = count(found.checked.len(), "file");
    if found.errors.is_empty() && found.warnings.is_empty() {
        return format!("Checked {files}. No errors.");
    }
    let mut problems = vec![count(found.errors.len(), "error")];
    if !found.warnings.is_empty() {
        problems.push(count(found.warnings.len(), "warning"));
    }
    format!("Checked {files}: {}.", problems.join(", "))
}

pub fn count(number: usize, noun: &str) -> String {
    if number == 1 {
        format!("1 {noun}")
    } else {
        format!("{number} {noun}s")
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn error(line: Option<u64>, column: Option<u64>) -> FileError {
        FileError {
            path: PathBuf::from("/home/example/.tako/settings.yaml"),
            line,
            column,
            message: "exec(ls): isn't a rule type.".to_string(),
        }
    }

    #[test]
    fn a_problem_starts_with_its_path_line_and_column() {
        assert_eq!(
            problem(&error(Some(4), Some(11)), "error"),
            "/home/example/.tako/settings.yaml:4:11: error: exec(ls): isn't a rule type."
        );
        assert_eq!(
            problem(&error(None, None), "warning"),
            "/home/example/.tako/settings.yaml: warning: exec(ls): isn't a rule type."
        );
    }

    #[test]
    fn a_problem_shows_control_codes_and_never_sends_them() {
        let error = FileError {
            path: PathBuf::from("/repo/.tako/arms/\u{1b}]0;title\u{7}.yaml"),
            line: None,
            column: None,
            message: "\u{1b}[2J isn't a rule.\nSecond line, é".to_string(),
        };
        assert_eq!(
            problem(&error, "error"),
            "/repo/.tako/arms/\\u{1b}]0;title\\u{7}.yaml: error: \\u{1b}[2J isn't a rule.\nSecond line, é"
        );
    }

    #[test]
    fn the_summary_counts_files_errors_and_warnings() {
        let mut found = FileCheckResult {
            checked: vec![PathBuf::from("a"), PathBuf::from("b")],
            ..FileCheckResult::default()
        };
        assert_eq!(summary(&found), "Checked 2 files. No errors.");
        found.warnings.push(error(None, None));
        assert_eq!(summary(&found), "Checked 2 files: 0 errors, 1 warning.");
        found.errors.push(error(None, None));
        assert_eq!(summary(&found), "Checked 2 files: 1 error, 1 warning.");
    }
}
