use std::collections::HashMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use tako_protocol::worktree::FileStatus;

use super::fields::{self, Fields};
use super::hooks::Hooks;
use super::{CHECKOUT_LIMIT, Extra, Git, GitError};

pub const SUBMODULE_MODE: &str = "160000";
const LINK_MODE: &str = "120000";
const NO_FILES: [&str; 4] = ["hash-object", "-t", "tree", "--stdin"];
const DIFF: [&str; 10] = [
    "diff",
    "--raw",
    "--numstat",
    "-z",
    "-M",
    "--no-abbrev",
    "--no-relative",
    "--no-ext-diff",
    "--no-textconv",
    "--ignore-submodules=dirty",
];
const ADD_NEW: [&str; 5] = [
    "add",
    "--intent-to-add",
    "--ignore-errors",
    "--pathspec-from-file=-",
    "--pathspec-file-nul",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub path: String,
    pub old_path: Option<String>,
    pub status: FileStatus,
    pub added: u32,
    pub removed: u32,
    pub modes: Modes,
    pub submodule_commit: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Modes {
    pub old: String,
    pub new: String,
}

impl Change {
    pub fn path_in_the_base(&self) -> &str {
        self.old_path.as_deref().unwrap_or(&self.path)
    }

    pub fn added_with_no_counts(path: String) -> Change {
        Change {
            path,
            old_path: None,
            status: FileStatus::Added,
            added: 0,
            removed: 0,
            modes: Modes::default(),
            submodule_commit: None,
        }
    }

    pub fn is_submodule(&self) -> bool {
        self.modes.old == SUBMODULE_MODE || self.modes.new == SUBMODULE_MODE
    }

    pub fn is_now_a_link(&self) -> bool {
        self.modes.new == LINK_MODE
    }
}

pub fn since(
    git: &Git,
    worktree: &Path,
    base: &str,
    untracked: &[&str],
) -> Result<Vec<Change>, GitError> {
    if untracked.is_empty() {
        return read(git, worktree, base, &[]);
    }
    let copy = index_with(git, worktree, untracked)?;
    read(git, worktree, base, &index_env(copy.path()))
}

pub fn between(
    git: &Git,
    folder: &Path,
    base: &str,
    commit: &str,
) -> Result<Vec<Change>, GitError> {
    read_against(git, folder, &[base, commit], &[], &[])
}

pub fn from_no_files(git: &Git, folder: &Path, commit: &str) -> Result<Vec<Change>, GitError> {
    let empty = git.read_input(folder, &NO_FILES, Vec::new())?;
    let empty = String::from_utf8_lossy(&empty);
    let patient = Extra {
        limit: Some(CHECKOUT_LIMIT),
        ..Extra::default()
    };
    read_with(git, folder, &[empty.trim(), commit], &[], patient)
}

pub fn since_only(
    git: &Git,
    folder: &Path,
    base: &str,
    only: &[&str],
) -> Result<Vec<Change>, GitError> {
    let literal = [("GIT_LITERAL_PATHSPECS", OsStr::new("1"))];
    read_against(git, folder, &[base], only, &literal)
}

pub struct IndexOfACommit {
    _temporary: tempfile::TempDir,
    index: PathBuf,
}

impl IndexOfACommit {
    pub fn read(git: &Git, folder: &Path, commit: &str) -> Result<IndexOfACommit, GitError> {
        let temporary = tempfile::tempdir().map_err(GitError::Files)?;
        let index = temporary.path().join("index");
        let extra = Extra {
            env: &index_env(&index),
            ..Extra::default()
        };
        git.with_hooks(Hooks::Off, folder)?
            .read_with(folder, &["read-tree", commit], extra)?;
        Ok(IndexOfACommit {
            _temporary: temporary,
            index,
        })
    }

    pub fn env(&self) -> [(&'static str, &OsStr); 1] {
        index_env(&self.index)
    }
}

pub fn index_env(index: &Path) -> [(&'static str, &OsStr); 1] {
    [("GIT_INDEX_FILE", index.as_os_str())]
}

fn read(
    git: &Git,
    worktree: &Path,
    base: &str,
    env: &[(&str, &OsStr)],
) -> Result<Vec<Change>, GitError> {
    read_against(git, worktree, &[base], &[], env)
}

fn read_against(
    git: &Git,
    folder: &Path,
    commits: &[&str],
    only: &[&str],
    env: &[(&str, &OsStr)],
) -> Result<Vec<Change>, GitError> {
    let extra = Extra {
        env,
        ..Extra::default()
    };
    read_with(git, folder, commits, only, extra)
}

fn read_with(
    git: &Git,
    folder: &Path,
    commits: &[&str],
    only: &[&str],
    extra: Extra,
) -> Result<Vec<Change>, GitError> {
    let args = [&DIFF[..], commits, &["--"], only].concat();
    let printed = git.read_with(folder, &args, extra)?;
    parse(&printed).ok_or_else(|| fields::unreadable(&args))
}

pub fn index_with(
    git: &Git,
    worktree: &Path,
    untracked: &[&str],
) -> Result<tempfile::NamedTempFile, GitError> {
    let args = ["rev-parse", "--path-format=absolute", "--git-path", "index"];
    let index = git.read_line(worktree, &args)?;
    let copy = tempfile::NamedTempFile::new().map_err(GitError::Files)?;
    std::fs::copy(&index, copy.path()).map_err(GitError::Files)?;
    let extra = Extra {
        env: &[
            ("GIT_INDEX_FILE", copy.path().as_os_str()),
            ("GIT_LITERAL_PATHSPECS", OsStr::new("1")),
        ],
        input: Some(fields::joined(untracked.iter().copied())),
        ..Extra::default()
    };
    git.with_hooks(Hooks::Off, worktree)?
        .read_with(worktree, &ADD_NEW, extra)?;
    Ok(copy)
}

fn parse(printed: &[u8]) -> Option<Vec<Change>> {
    let mut fields = Fields::new(printed).peekable();
    let mut changes = Vec::new();
    while let Some(line) = fields.next_if(|field| field.starts_with(':')) {
        changes.push(raw_change(&line, &mut fields)?);
    }
    let mut counted = HashMap::new();
    while let Some(line) = fields.next() {
        let counts = counts(&line, &mut fields)?;
        counted.insert(counts.path, (counts.added, counts.removed));
    }
    for change in &mut changes {
        if let Some((added, removed)) = counted.get(&change.path) {
            change.added = *added;
            change.removed = *removed;
        }
    }
    Some(changes)
}

fn raw_change(line: &str, fields: &mut impl Iterator<Item = String>) -> Option<Change> {
    let columns: Vec<&str> = line.strip_prefix(':')?.split(' ').collect();
    let [old_mode, new_mode, _, new_object, status] = columns.as_slice() else {
        return None;
    };
    let first = fields.next()?;
    let (path, old_path, status) = match status.chars().next()? {
        'R' | 'C' => (fields.next()?, Some(first), FileStatus::Renamed),
        'A' => (first, None, FileStatus::Added),
        'D' => (first, None, FileStatus::Deleted),
        'U' => (first, None, FileStatus::Conflicted),
        _ => (first, None, FileStatus::Modified),
    };
    Some(Change {
        path,
        old_path,
        status,
        added: 0,
        removed: 0,
        modes: Modes {
            old: old_mode.to_string(),
            new: new_mode.to_string(),
        },
        submodule_commit: (*new_mode == SUBMODULE_MODE).then(|| new_object.to_string()),
    })
}

struct Counts {
    path: String,
    added: u32,
    removed: u32,
}

fn counts(line: &str, fields: &mut impl Iterator<Item = String>) -> Option<Counts> {
    let mut columns = line.splitn(3, '\t');
    let added = columns.next()?.parse().unwrap_or(0);
    let removed = columns.next()?.parse().unwrap_or(0);
    let path = match columns.next()? {
        "" => {
            fields.next()?;
            fields.next()?
        }
        path => path.to_string(),
    };
    Some(Counts {
        path,
        added,
        removed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_repo::{self, TestRepo};

    const TEN_LINES: &str = "1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n";

    fn change(path: &str, status: FileStatus, added: u32, removed: u32) -> Change {
        Change {
            path: path.to_string(),
            old_path: None,
            status,
            added,
            removed,
            modes: Modes {
                old: mode_unless(status == FileStatus::Added),
                new: mode_unless(status == FileStatus::Deleted),
            },
            submodule_commit: None,
        }
    }

    fn mode_unless(is_missing: bool) -> String {
        let mode = if is_missing { "000000" } else { "100644" };
        mode.to_string()
    }

    fn since_head(repo: &TestRepo, untracked: &[&str]) -> Vec<Change> {
        since(&test_repo::git(), repo.path(), "HEAD", untracked).unwrap()
    }

    #[test]
    fn counts_the_lines_of_each_kind_of_change() {
        let repo = TestRepo::new();
        repo.write("edited.txt", TEN_LINES);
        repo.write("deleted.txt", "1\n2\n");
        repo.write("image.bin", b"\0one");
        repo.commit("First");
        repo.write("edited.txt", TEN_LINES.replace("5\n", "five\nand a half\n"));
        std::fs::remove_file(repo.path().join("deleted.txt")).unwrap();
        repo.write("image.bin", b"\0two");
        repo.write("two\nlines.txt", "new\n");
        assert_eq!(
            since_head(&repo, &["two\nlines.txt"]),
            [
                change("deleted.txt", FileStatus::Deleted, 0, 2),
                change("edited.txt", FileStatus::Modified, 2, 1),
                change("image.bin", FileStatus::Modified, 0, 0),
                change("two\nlines.txt", FileStatus::Added, 1, 0),
            ]
        );
    }

    #[test]
    fn a_moved_file_git_doesnt_know_yet_is_a_rename() {
        let repo = TestRepo::new();
        repo.write("old.txt", TEN_LINES);
        repo.commit("First");
        std::fs::remove_file(repo.path().join("old.txt")).unwrap();
        repo.write("new\nname.txt", format!("{TEN_LINES}11\n"));
        let expected = Change {
            old_path: Some("old.txt".to_string()),
            ..change("new\nname.txt", FileStatus::Renamed, 1, 0)
        };
        assert_eq!(since_head(&repo, &["new\nname.txt"]), [expected]);
    }

    #[test]
    fn your_index_stays_as_it_is() {
        let repo = TestRepo::with_a_commit();
        repo.write("new.txt", "new\n");
        let before = std::fs::read(repo.path().join(".git/index")).unwrap();
        assert_eq!(since_head(&repo, &["new.txt"]).len(), 1);
        let after = std::fs::read(repo.path().join(".git/index")).unwrap();
        assert_eq!(after, before);
        assert_eq!(repo.git(&["status", "--porcelain"]), "?? new.txt");
    }

    #[test]
    fn a_name_with_pattern_characters_adds_only_that_file() {
        let repo = TestRepo::with_a_commit();
        repo.write("*.txt", "star\n");
        repo.write("a.txt", "a\n");
        assert_eq!(
            since_head(&repo, &["*.txt"]),
            [change("*.txt", FileStatus::Added, 1, 0)]
        );
    }

    #[test]
    fn a_submodule_keeps_its_commit() {
        let repo = TestRepo::with_a_submodule("mod");
        let commit = ["commit", "-q", "--allow-empty", "-m", "Second"];
        test_repo::git_in(&repo.path().join("mod"), &commit);
        let changes = since_head(&repo, &[]);
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].path, "mod");
        assert!(changes[0].submodule_commit.is_some());
    }

    #[test]
    fn a_whole_commit_counts_every_file() {
        let repo = TestRepo::new();
        repo.write("src/a.txt", TEN_LINES);
        repo.write("b.txt", "1");
        repo.commit("First");
        repo.write("b.txt", "1\n2\n");
        let changes = from_no_files(&test_repo::git(), repo.path(), "HEAD").unwrap();
        let expected = [
            change("b.txt", FileStatus::Added, 1, 0),
            change("src/a.txt", FileStatus::Added, 10, 0),
        ];
        assert_eq!(changes, expected);
    }

    #[test]
    fn output_tako_cant_read_is_an_error() {
        assert_eq!(parse(b":100644 M\0a.txt\0"), None);
        assert_eq!(parse(b"not a count\0"), None);
        assert_eq!(parse(b""), Some(Vec::new()));
    }
}
