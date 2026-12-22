use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::storage::{FileCheckResult, FileError};

use crate::agents;
use crate::daemon::Daemon;
use crate::mcp;
use crate::params::field;
use crate::rules;
use crate::syntax_themes;

pub fn check(daemon: &Daemon, params: Option<&Value>) -> Result<FileCheckResult, RpcError> {
    let folders: Vec<PathBuf> = field(params, "folders")?;
    if let Some(folder) = folders.iter().find(|folder| !is_folder(folder)) {
        return Err(RpcError::bad_folder(folder));
    }
    Ok(check_folders(&daemon.config().home, &folders))
}

pub fn check_folders(home: &Path, folders: &[PathBuf]) -> FileCheckResult {
    let mut found = FileCheckResult::default();
    agents::load::check(home, &mut found);
    rules::check::check(home, folders, &mut found);
    mcp::problems::check(home, folders, &mut found);
    syntax_themes::check(home, &mut found);
    found
}

pub fn error_at(file: &Path, needle: &str, message: String) -> FileError {
    let place = fs::read_to_string(file)
        .ok()
        .and_then(|contents| place_of(&contents, needle));
    FileError {
        path: file.to_path_buf(),
        line: place.map(|(line, _)| line),
        column: place.map(|(_, column)| column),
        message,
    }
}

pub fn place_of(contents: &str, needle: &str) -> Option<(u64, u64)> {
    if needle.is_empty() {
        return None;
    }
    contents
        .lines()
        .enumerate()
        .find_map(|(index, line)| Some((index, line.find(needle)?)))
        .map(|(index, start)| (index as u64 + 1, start as u64 + 1))
}

fn is_folder(folder: &Path) -> bool {
    folder.is_absolute() && fs::metadata(folder).is_ok_and(|meta| meta.is_dir())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_line_and_column_of_the_first_match() {
        let contents = "allow:\n    - run(npm test *)\n    - exec(ls)\n";
        assert_eq!(place_of(contents, "exec(ls)"), Some((3, 7)));
    }

    #[test]
    fn no_match_or_an_empty_needle_has_no_place() {
        assert_eq!(place_of("allow: []\n", "deny"), None);
        assert_eq!(place_of("allow: []\n", ""), None);
    }
}
