use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tako_protocol::storage::RepoId;
use tako_protocol::worktree::FileStatus;

use crate::atomic;
use crate::git::changes::{self, Change};
use crate::git::{Git, GitError, attributes};
use crate::story::shown_last::is_lockfile;
use crate::trust::record::{create_folder, repo_folder};

const LINES_FILE: &str = "lines.json";
const HEAD: [&str; 4] = ["rev-parse", "--verify", "--quiet", "HEAD"];
const NO_COMMIT_YET: Option<i32> = Some(1);
const LONGEST_FILE: u64 = 4 * 1024 * 1024;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lines {
    pub commit: Option<String>,
    files: BTreeMap<String, u32>,
    left_out: BTreeSet<String>,
}

impl Lines {
    pub fn in_git(git: &Git, folder: &Path, before: Lines) -> Result<Lines, GitError> {
        let Some(commit) = head(git, folder)? else {
            return Ok(Lines::default());
        };
        if before.commit.as_ref() == Some(&commit) {
            return Ok(before);
        }
        let files = match before.newer_files(git, folder, &commit) {
            Some(files) => files,
            None => {
                let changes = changes::from_no_files(git, folder, &commit)?;
                counted(BTreeMap::new(), changes)
            }
        };
        let names = files.keys().map(String::as_str);
        let mut left_out = attributes::not_written_here_in(git, folder, &commit, names)?;
        let lockfiles = files.keys().filter(|path| is_lockfile(path));
        left_out.extend(lockfiles.cloned());
        Ok(Lines {
            commit: Some(commit),
            files,
            left_out,
        })
    }

    pub fn in_a_folder(folder: &Path, paths: impl IntoIterator<Item = impl AsRef<str>>) -> Lines {
        let mut lines = Lines::default();
        for path in paths {
            let path = path.as_ref();
            if is_lockfile(path) {
                continue;
            }
            if let Ok(Some(count)) = lines_of(&folder.join(path)) {
                lines.files.insert(path.to_string(), count);
            }
        }
        lines
    }

    pub fn with_no_counts(paths: impl IntoIterator<Item = impl AsRef<str>>) -> Lines {
        let same_size = |path: &str| (path.to_string(), 1);
        Lines {
            files: paths
                .into_iter()
                .map(|path| same_size(path.as_ref()))
                .collect(),
            ..Lines::default()
        }
    }

    #[cfg(test)]
    pub fn with_counts(files: &[(&str, u32)]) -> Lines {
        let files = files.iter().map(|(path, lines)| (path.to_string(), *lines));
        Lines {
            files: files.collect(),
            ..Lines::default()
        }
    }

    fn newer_files(&self, git: &Git, folder: &Path, commit: &str) -> Option<BTreeMap<String, u32>> {
        let before = self.commit.as_ref()?;
        let changes = changes::between(git, folder, before, commit).ok()?;
        Some(counted(self.files.clone(), changes))
    }

    pub fn on_the_map(&self) -> impl Iterator<Item = (&str, u32)> {
        let shown = self.files.iter();
        shown
            .filter(|(path, lines)| **lines > 0 && !self.left_out.contains(*path))
            .map(|(path, lines)| (path.as_str(), *lines))
    }

    pub fn of(&self, path: &str) -> Option<u32> {
        self.files.get(path).copied()
    }

    pub fn from_cache(cache: &Path, repo: &RepoId) -> Lines {
        let text = fs::read(cached(cache, repo)).unwrap_or_default();
        serde_json::from_slice(&text).unwrap_or_default()
    }

    pub fn keep(&self, cache: &Path, repo: &RepoId) -> io::Result<()> {
        let path = cached(cache, repo);
        path.parent().map(create_folder).transpose()?;
        atomic::replace_file(&path, &serde_json::to_vec(self)?)
    }
}

fn cached(cache: &Path, repo: &RepoId) -> PathBuf {
    repo_folder(cache, repo).join(LINES_FILE)
}

fn head(git: &Git, folder: &Path) -> Result<Option<String>, GitError> {
    match git.read_line(folder, &HEAD) {
        Ok(commit) => Ok(Some(commit)),
        Err(GitError::Failed { exit, .. }) if exit == NO_COMMIT_YET => Ok(None),
        Err(error) => Err(error),
    }
}

fn counted(mut files: BTreeMap<String, u32>, changes: Vec<Change>) -> BTreeMap<String, u32> {
    let before: Vec<u32> = changes
        .iter()
        .map(|change| files.remove(change.path_in_the_base()).unwrap_or(0))
        .collect();
    for (change, before) in changes.into_iter().zip(before) {
        let has_lines = change.status != FileStatus::Deleted
            && !change.is_submodule()
            && !change.is_now_a_link();
        if has_lines {
            let lines = before.saturating_add(change.added);
            files.insert(change.path, lines.saturating_sub(change.removed));
        }
    }
    files
}

fn lines_of(path: &Path) -> io::Result<Option<u32>> {
    let kind = fs::symlink_metadata(path)?;
    if !kind.is_file() || kind.len() > LONGEST_FILE {
        return Ok(None);
    }
    let mut bytes = Vec::new();
    fs::File::open(path)?.read_to_end(&mut bytes)?;
    if bytes.contains(&0) {
        return Ok(None);
    }
    let lines = bytes.split_inclusive(|byte| *byte == b'\n').count();
    Ok(u32::try_from(lines).ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_repo::{self, TestRepo};

    fn count(repo: &TestRepo, before: Lines) -> Lines {
        Lines::in_git(&test_repo::git(), repo.path(), before).unwrap()
    }

    fn shown(lines: &Lines) -> Vec<(&str, u32)> {
        lines.on_the_map().collect()
    }

    fn text(lines: usize) -> String {
        (0..lines).map(|line| format!("line {line}\n")).collect()
    }

    #[test]
    fn counts_code_and_leaves_out_what_nobody_wrote_by_hand() {
        let repo = TestRepo::new();
        repo.write("src/a.ts", text(3));
        repo.write("api/a.pb.go", text(40));
        repo.write("vendor/lib.js", text(50));
        repo.write("package-lock.json", text(60));
        repo.write("logo.png", b"\0png");
        repo.write("empty.ts", "");
        repo.write(
            ".gitattributes",
            "*.pb.go linguist-generated\nvendor/** linguist-vendored\n",
        );
        repo.commit("First");
        let lines = count(&repo, Lines::default());
        assert_eq!(shown(&lines), [(".gitattributes", 2), ("src/a.ts", 3)]);
    }

    #[test]
    fn a_new_commit_counts_only_what_changed() {
        let repo = TestRepo::new();
        repo.write("a.ts", text(10));
        repo.write("b.ts", text(4));
        repo.write("gone.ts", text(2));
        repo.commit("First");
        let first = count(&repo, Lines::default());
        repo.write("a.ts", text(12));
        fs::rename(repo.path().join("b.ts"), repo.path().join("c.ts")).unwrap();
        fs::remove_file(repo.path().join("gone.ts")).unwrap();
        repo.git(&["add", "-A"]);
        repo.commit("Second");
        let second = count(&repo, first);
        assert_eq!(shown(&second), [("a.ts", 12), ("c.ts", 4)]);
        assert_eq!(second, count(&repo, Lines::default()));
    }

    #[test]
    fn a_commit_that_is_gone_counts_all_again() {
        let repo = TestRepo::with_a_commit();
        repo.write("a.ts", text(5));
        repo.commit("Second");
        let old = Lines {
            commit: Some("1".repeat(40)),
            ..Lines::default()
        };
        assert_eq!(count(&repo, old).of("a.ts"), Some(5));
    }

    #[test]
    fn no_commit_yet_has_no_lines_and_no_repo_is_an_error() {
        let repo = TestRepo::new();
        assert_eq!(count(&repo, Lines::default()), Lines::default());
        let folder = tempfile::tempdir().unwrap();
        let read = Lines::in_git(&test_repo::git(), folder.path(), Lines::default());
        assert!(read.is_err());
    }

    #[test]
    fn a_folder_with_no_repo_counts_its_text() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join("a.txt"), "one\ntwo").unwrap();
        fs::write(folder.path().join("b.bin"), b"\0").unwrap();
        let lines = Lines::in_a_folder(folder.path(), ["a.txt", "b.bin", "gone.txt"]);
        assert_eq!(shown(&lines), [("a.txt", 2)]);
    }

    #[test]
    fn the_cache_gives_back_what_was_counted() {
        let cache = tempfile::tempdir().unwrap();
        let repo = RepoId("github.com/acme/api".to_string());
        assert_eq!(Lines::from_cache(cache.path(), &repo), Lines::default());
        let source = TestRepo::with_a_commit();
        let lines = count(&source, Lines::default());
        lines.keep(cache.path(), &repo).unwrap();
        assert_eq!(Lines::from_cache(cache.path(), &repo), lines);
    }
}
