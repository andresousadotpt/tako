use std::path::Path;

use super::fields::Fields;
use super::objects::filters;
use super::{CHECKOUT_LIMIT, Git, GitError};

const FILTER: &str = "lfs";
pub const SETTINGS: [&str; 2] = ["filter.lfs.process", "filter.lfs.clean"];

pub fn is_set_up(git: &Git, worktree: &Path) -> Result<bool, GitError> {
    for name in SETTINGS {
        if git
            .read_lines(worktree, &["config", "--get", name])?
            .is_some_and(|values| !values.is_empty())
        {
            return Ok(true);
        }
    }
    Ok(false)
}

pub fn tracks_any(git: &Git, worktree: &Path, names: Vec<u8>) -> Result<bool, GitError> {
    let paths: Vec<String> = Fields::new(&names)
        .filter(|path| !path.is_empty())
        .collect();
    tracks_any_of(git, worktree, &paths)
}

pub fn tracks_any_of(git: &Git, worktree: &Path, paths: &[String]) -> Result<bool, GitError> {
    if paths.is_empty() {
        return Ok(false);
    }
    let paths: Vec<&str> = paths.iter().map(String::as_str).collect();
    let filters = filters(git, worktree, &paths)?;
    Ok(filters.iter().any(|filter| filter == FILTER))
}

pub fn push(git: &Git, worktree: &Path, remote: &str, branch: &str) -> Result<(), GitError> {
    let branch = format!("refs/heads/{branch}");
    git.write(worktree, &["lfs", "push", remote, &branch], CHECKOUT_LIMIT)
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::fs;

    use super::*;
    use crate::git::test_repo::{self, TestRepo};

    #[test]
    fn runs_git_lfs_for_the_branch() {
        let repo = TestRepo::with_a_commit();
        let tools = TestRepo::new();
        let log = tools.path().join("log");
        let script = format!("#!/bin/sh\necho \"$*\" > '{}'\n", log.display());
        tools.write_program("git-lfs", &script);
        let search_path = format!("{}:/usr/bin:/bin", tools.path().display());
        let git = test_repo::git().with_search_path(OsString::from(search_path));
        push(&git, repo.path(), "origin", "tako/retry").unwrap();
        assert_eq!(
            fs::read_to_string(log).unwrap(),
            "push origin refs/heads/tako/retry\n"
        );
    }
}
