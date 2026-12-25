use std::ffi::OsStr;
use std::path::Path;

use super::changes::index_env;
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
    Ok(is_any_set(&filters(git, worktree, paths)?))
}

pub fn has_filter_in(
    git: &Git,
    folder: &Path,
    commit: &str,
    paths: &[&str],
) -> Result<bool, GitError> {
    let temporary = tempfile::tempdir().map_err(GitError::Files)?;
    let index = temporary.path().join("index");
    let env = index_env(&index);
    let extra = Extra {
        env: &env,
        ..Extra::default()
    };
    git.read_with(folder, &["read-tree", commit], extra)?;
    let filters = filters_with(git, folder, &["--cached"], &env, paths)?;
    Ok(is_any_set(&filters))
}

fn is_any_set(filters: &[String]) -> bool {
    filters
        .iter()
        .any(|value| !NO_FILTER.contains(&value.as_str()))
}

pub fn filters(git: &Git, worktree: &Path, paths: &[&str]) -> Result<Vec<String>, GitError> {
    filters_with(git, worktree, &[], &[], paths)
}

fn filters_with(
    git: &Git,
    folder: &Path,
    options: &[&str],
    env: &[(&str, &OsStr)],
    paths: &[&str],
) -> Result<Vec<String>, GitError> {
    let extra = Extra {
        env,
        input: Some(fields::joined(paths.iter().copied())),
        ..Extra::default()
    };
    let args = [&["check-attr"], options, &["-z", "--stdin", "filter"]].concat();
    let printed = git.read_with(folder, &args, extra)?;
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

    #[test]
    fn finds_the_filters_a_commit_has() {
        let repo = TestRepo::with_a_commit();
        repo.write(".gitattributes", "*.psd filter=lfs\n");
        repo.commit("Large files");
        repo.write(".gitattributes", "*.txt filter=lfs\n");
        let has = |commit: &str, path: &str| {
            has_filter_in(&test_repo::git(), repo.path(), commit, &[path]).unwrap()
        };
        assert!(has("HEAD", "a.psd"));
        assert!(!has("HEAD", "a.txt"));
        assert!(!has("HEAD~1", "a.psd"));
        assert_eq!(repo.git(&["status", "--porcelain"]), "M .gitattributes");
    }
}
