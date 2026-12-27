use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::file::{FileFindResult, FoundFile};
use tako_protocol::storage::{FileCheckResult, FileError};
use tako_protocol::types::SessionId;

use crate::agents;
use crate::daemon::Daemon;
use crate::definitions;
use crate::files;
use crate::mcp;
use crate::params::field;
use crate::rules;
use crate::syntax_themes;

const FILES_FOUND: usize = 10;
const MOST_FILES_FOUND: usize = 50;

pub async fn find(daemon: Arc<Daemon>, params: Option<Value>) -> Result<FileFindResult, RpcError> {
    let session: SessionId = field(params.as_ref(), "session")?;
    let query: String = field(params.as_ref(), "query")?;
    let limit: Option<usize> = field(params.as_ref(), "limit")?;
    let limit = limit.unwrap_or(FILES_FOUND).min(MOST_FILES_FOUND);
    let session = daemon.session_file(&session)?;
    let listed = files::list(daemon.file_lists(), &session.folders).await;
    let search = move || {
        let found = files::best(&query, &listed.folders, limit);
        let files = found.into_iter().map(|(folder, path)| FoundFile {
            folder: folder.to_path_buf(),
            path: PathBuf::from(path),
            repo: session.newest_repo_of(folder).cloned(),
        });
        FileFindResult {
            files: files.collect(),
            failed: listed.failed,
            cut_short: listed.cut_short,
        }
    };
    tokio::task::spawn_blocking(search)
        .await
        .map_err(|error| RpcError::internal(error.to_string()))
}

pub fn check(daemon: &Daemon, params: Option<&Value>) -> Result<FileCheckResult, RpcError> {
    let folders: Vec<PathBuf> = field(params, "folders")?;
    if let Some(folder) = folders.iter().find(|folder| !is_folder(folder)) {
        return Err(RpcError::bad_folder(folder));
    }
    Ok(check_folders(daemon, &folders))
}

pub fn check_folders(daemon: &Daemon, folders: &[PathBuf]) -> FileCheckResult {
    let home = &daemon.config().home;
    let own = |folder: &PathBuf| (folder.clone(), daemon.trust().repo_or_folder(folder));
    let folders: Vec<_> = folders.iter().map(own).collect();
    let mut found = FileCheckResult::default();
    agents::load::check(home, &mut found);
    definitions::check::check(home, &folders, &mut found);
    rules::check::check(home, &folders, &mut found);
    mcp::problems::check(home, &folders, &mut found);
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
