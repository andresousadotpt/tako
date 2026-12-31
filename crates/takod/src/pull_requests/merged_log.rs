use std::env;
use std::io::{self, ErrorKind};
use std::path::Path;

use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use tako_protocol::session::with_a_tilde;
use tako_protocol::storage::RepoId;

use crate::error::without_code;
use crate::json_lines;
use crate::repos_with::repos_with;
use crate::trust::record::{create_folder, repo_folder};

const MERGED_FILE: &str = "merged.jsonl";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Merged {
    pub repo: RepoId,
    pub line: Line,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Line {
    pub at: Timestamp,
    pub url: String,
}

pub fn add(home: &Path, merged: &[Merged]) {
    for Merged { repo, line } in merged {
        if let Err(error) = add_once(home, repo, line) {
            tracing::warn!(%error, %repo, "can't log a merged pull request");
        }
    }
}

fn add_once(home: &Path, repo: &RepoId, line: &Line) -> io::Result<()> {
    let folder = repo_folder(home, repo);
    let path = folder.join(MERGED_FILE);
    if read(&path)?.iter().any(|known| known.url == line.url) {
        return Ok(());
    }
    create_folder(&folder)?;
    json_lines::append(&path, line)
}

pub fn every(home: &Path) -> io::Result<Vec<Merged>> {
    let mut merged = Vec::new();
    for repo in repos_with(MERGED_FILE, home) {
        let path = repo_folder(home, &repo).join(MERGED_FILE);
        let lines = read(&path).map_err(|error| cant_read(&path, &error))?;
        merged.extend(lines.into_iter().map(|line| Merged {
            repo: repo.clone(),
            line,
        }));
    }
    Ok(merged)
}

fn cant_read(path: &Path, error: &io::Error) -> io::Error {
    let path = with_a_tilde(path, env::home_dir().as_deref());
    let reason = without_code(error);
    io::Error::new(error.kind(), format!("can't read {path}: {reason}"))
}

fn read(path: &Path) -> io::Result<Vec<Line>> {
    match json_lines::read_after(path, 0) {
        Ok(added) => Ok(added.lines),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn merged(number: u64, at: &str) -> Merged {
        Merged {
            repo: RepoId("github.com/acme/api".to_string()),
            line: Line {
                at: at.parse().unwrap(),
                url: format!("https://github.com/acme/api/pull/{number}"),
            },
        }
    }

    #[test]
    fn a_merged_pull_request_is_one_line_however_often_its_added() {
        let home = tempfile::tempdir().unwrap();
        let first = merged(12, "2026-12-21T11:00:00+01:00");
        add(home.path(), std::slice::from_ref(&first));
        add(home.path(), &[first, merged(13, "2026-12-22T10:00:00Z")]);
        let path = home.path().join("repos/github.com/acme/api/merged.jsonl");
        assert_eq!(
            fs::read_to_string(path).unwrap(),
            "{\"at\":\"2026-12-21T10:00:00Z\",\"url\":\"https://github.com/acme/api/pull/12\"}\n\
             {\"at\":\"2026-12-22T10:00:00Z\",\"url\":\"https://github.com/acme/api/pull/13\"}\n"
        );
    }
}
