use std::path::Path;

use super::fields::{self, Fields};
use super::{Extra, Git, GitError};

const NO_FILTER: [&str; 2] = ["unspecified", "unset"];

pub fn size(git: &Git, worktree: &Path, commit: &str, path: &str) -> Result<u64, GitError> {
    let args = ["cat-file", "-s", &object(commit, path)];
    let printed = git.read_line(worktree, &args)?;
    printed.parse().map_err(|_| fields::unreadable(&args))
}

pub fn content(git: &Git, worktree: &Path, commit: &str, path: &str) -> Result<Vec<u8>, GitError> {
    git.read(worktree, &["cat-file", "--filters", &object(commit, path)])
}

pub fn content_as_committed(
    git: &Git,
    worktree: &Path,
    commit: &str,
    path: &str,
) -> Result<Vec<u8>, GitError> {
    git.read(worktree, &["cat-file", "blob", &object(commit, path)])
}

fn object(commit: &str, path: &str) -> String {
    format!("{commit}:{path}")
}

pub fn has_filter(git: &Git, worktree: &Path, paths: &[&str]) -> Result<bool, GitError> {
    let filters = filters(git, worktree, paths)?;
    Ok(filters
        .iter()
        .any(|value| !NO_FILTER.contains(&value.as_str())))
}

pub fn filters(git: &Git, worktree: &Path, paths: &[&str]) -> Result<Vec<String>, GitError> {
    let extra = Extra {
        input: Some(fields::joined(paths.iter().copied())),
        ..Extra::default()
    };
    let args = ["check-attr", "-z", "--stdin", "filter"];
    let printed = git.read_with(worktree, &args, extra)?;
    Ok(Fields::new(&printed).skip(2).step_by(3).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_repo::{self, TestRepo};

    #[test]
    fn reads_a_file_as_it_was_in_a_commit() {
        let repo = TestRepo::with_a_commit();
        repo.write("README.md", "# changed\n");
        let git = test_repo::git();
        assert_eq!(size(&git, repo.path(), "HEAD", "README.md").unwrap(), 6);
        let content = content(&git, repo.path(), "HEAD", "README.md").unwrap();
        assert_eq!(content, b"# api\n");
    }

    #[test]
    fn finds_a_filter_on_any_of_the_paths() {
        let repo = TestRepo::with_a_commit();
        repo.write(".gitattributes", "*.psd filter=lfs\n*.txt -filter\n");
        let has = |paths: &[&str]| has_filter(&test_repo::git(), repo.path(), paths).unwrap();
        assert!(has(&["a.txt", "two\nlines.psd"]));
        assert!(!has(&["a.txt", "README.md"]));
    }
}
