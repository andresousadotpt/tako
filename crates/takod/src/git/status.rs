use std::fmt;
use std::path::Path;

use super::changes::SUBMODULE_MODE;
use super::fields::{self, Fields};
use super::inside_submodule::InsideSubmodule;
use super::submodules::{Gitlink, gitlinks};
use super::{Git, GitError};

const ARGS: [&str; 6] = [
    "status",
    "--porcelain=v2",
    "--branch",
    "-z",
    "--untracked-files=all",
    "--ignore-submodules=dirty",
];
const IGNORED: &str = "--ignored=matching";
const HEAD_COMMIT: &str = "# branch.oid ";
const NO_COMMIT: &str = "(initial)";
const IGNORED_PATH: &str = "! ";
const CHANGED: LineFormat = LineFormat {
    mark: "1",
    kind: Kind::Tracked,
    columns_before_path: &["XY", "sub", "mH", "mI", "mW", "hH", "hI"],
};
const RENAMED: LineFormat = LineFormat {
    mark: "2",
    kind: Kind::Tracked,
    columns_before_path: &["XY", "sub", "mH", "mI", "mW", "hH", "hI", "Xscore"],
};
const CONFLICTED: LineFormat = LineFormat {
    mark: "u",
    kind: Kind::Conflicted,
    columns_before_path: &["XY", "sub", "m1", "m2", "m3", "mW", "h1", "h2", "h3"],
};
const UNTRACKED: LineFormat = LineFormat {
    mark: "?",
    kind: Kind::Untracked,
    columns_before_path: &[],
};
const FORMATS: [LineFormat; 4] = [CHANGED, RENAMED, CONFLICTED, UNTRACKED];

struct LineFormat {
    mark: &'static str,
    kind: Kind,
    columns_before_path: &'static [&'static str],
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Status {
    pub head: String,
    pub entries: Vec<Entry>,
    pub ignored: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub path: String,
    pub old_path: Option<String>,
    pub kind: Kind,
    pub state: String,
}

impl Entry {
    pub fn can_be_committed(&self) -> bool {
        !self.path.ends_with('/') && !self.is_dirty_only_inside_a_submodule()
    }

    pub fn is_dirty_only_inside_a_submodule(&self) -> bool {
        let mut columns = self.state.split(' ');
        let (staged_and_not, submodule) = (columns.next(), columns.next());
        staged_and_not.is_some_and(|state| state.starts_with('.'))
            && submodule.is_some_and(|state| state.starts_with("S."))
    }

    pub fn commit_in_the_index(&self) -> Option<&str> {
        self.state.split(' ').next_back()
    }

    fn of_a_submodule(gitlink: Gitlink, inside: Inside) -> Entry {
        let Gitlink { path, commit } = gitlink;
        let mode = SUBMODULE_MODE;
        Entry {
            path,
            old_path: None,
            kind: Kind::Tracked,
            state: format!(".M S.{inside} {mode} {mode} {mode} {commit} {commit}"),
        }
    }

    fn add_changes_inside(&mut self, inside: Inside) {
        if let Some((staged_and_not, rest)) = self.state.split_once(' ')
            && let Some((submodule, rest)) = rest.split_once(' ')
        {
            let staged = staged_and_not.chars().next().unwrap_or('.');
            let new_commits = submodule.chars().nth(1).unwrap_or('.');
            self.state = format!("{staged}M S{new_commits}{inside} {rest}");
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Inside {
    has_changes: bool,
    has_new_files: bool,
}

impl Inside {
    fn read(git: &Git, submodule: &Path) -> Result<Inside, GitError> {
        let inside = InsideSubmodule::of(git, submodule)?;
        let entries = read(inside.git(), submodule)?.entries;
        let is_new = |entry: &Entry| entry.kind == Kind::Untracked;
        Ok(Inside {
            has_changes: !entries.iter().all(is_new),
            has_new_files: entries.iter().any(is_new),
        })
    }

    fn is_clean(self) -> bool {
        !self.has_changes && !self.has_new_files
    }
}

impl fmt::Display for Inside {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let changes = if self.has_changes { 'M' } else { '.' };
        let new_files = if self.has_new_files { 'U' } else { '.' };
        write!(formatter, "{changes}{new_files}")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Tracked,
    Conflicted,
    Untracked,
}

pub fn read(git: &Git, worktree: &Path) -> Result<Status, GitError> {
    read_with(git, worktree, &ARGS)
}

pub fn read_with_ignored(git: &Git, worktree: &Path) -> Result<Status, GitError> {
    let mut args = ARGS.to_vec();
    args.push(IGNORED);
    read_with(git, worktree, &args)
}

fn read_with(git: &Git, worktree: &Path, args: &[&str]) -> Result<Status, GitError> {
    let printed = git.read(worktree, args)?;
    let mut status = parse(&printed).ok_or_else(|| fields::unreadable(args))?;
    add_changes_inside_submodules(git, worktree, &mut status.entries)?;
    Ok(status)
}

fn add_changes_inside_submodules(
    git: &Git,
    worktree: &Path,
    entries: &mut Vec<Entry>,
) -> Result<(), GitError> {
    for gitlink in gitlinks(git, worktree)? {
        if !gitlink.is_checked_out_in(worktree)? {
            continue;
        }
        let inside = Inside::read(git, &worktree.join(&gitlink.path))?;
        if inside.is_clean() {
            continue;
        }
        match entries.iter_mut().find(|entry| entry.path == gitlink.path) {
            Some(entry) if entry.kind == Kind::Tracked => entry.add_changes_inside(inside),
            Some(_) => {}
            None => entries.push(Entry::of_a_submodule(gitlink, inside)),
        }
    }
    Ok(())
}

fn parse(printed: &[u8]) -> Option<Status> {
    let mut fields = Fields::new(printed);
    let mut status = Status::default();
    while let Some(line) = fields.next() {
        if let Some(commit) = line.strip_prefix(HEAD_COMMIT) {
            status.head = commit.replace(NO_COMMIT, "");
        } else if let Some(path) = line.strip_prefix(IGNORED_PATH) {
            status.ignored.push(path.to_string());
        } else if !line.starts_with('#') {
            status.entries.push(entry(&line, &mut fields)?);
        }
    }
    Some(status)
}

fn entry(line: &str, fields: &mut Fields) -> Option<Entry> {
    let (mark, rest) = line.split_once(' ')?;
    let format = FORMATS.iter().find(|format| format.mark == mark)?;
    let before_path = format.columns_before_path.len();
    let mut columns = rest.splitn(before_path + 1, ' ');
    let state: Vec<&str> = columns.by_ref().take(before_path).collect();
    Some(Entry {
        path: columns.next()?.to_string(),
        old_path: if mark == RENAMED.mark {
            fields.next()
        } else {
            None
        },
        kind: format.kind,
        state: state.join(" "),
    })
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::git::test_repo::{self, TestRepo};

    fn status_of(repo: &TestRepo) -> Status {
        read(&test_repo::git(), repo.path()).unwrap()
    }

    fn paths(status: &Status) -> Vec<(&str, Kind)> {
        status
            .entries
            .iter()
            .map(|entry| (entry.path.as_str(), entry.kind))
            .collect()
    }

    #[test]
    fn a_clean_worktree_has_a_head_and_no_entries() {
        let repo = TestRepo::with_a_commit();
        let head = repo.git(&["rev-parse", "HEAD"]);
        assert_eq!(
            status_of(&repo),
            Status {
                head,
                ..Status::default()
            }
        );
    }

    #[test]
    fn lists_changed_and_untracked_files_with_any_name() {
        let repo = TestRepo::with_a_commit();
        repo.write("README.md", "# changed\n");
        repo.write("new folder/two\nlines \"é\".txt", "new\n");
        assert_eq!(
            paths(&status_of(&repo)),
            [
                ("README.md", Kind::Tracked),
                ("new folder/two\nlines \"é\".txt", Kind::Untracked),
            ]
        );
    }

    #[test]
    fn an_ignored_folder_is_one_entry_that_ends_with_a_slash() {
        let repo = TestRepo::new();
        repo.write(".gitignore", "target/\n*.log\n.env\n");
        repo.commit("First");
        repo.write(".env", "TOKEN=example\n");
        repo.write("new/two\nlines.log", "one\n");
        repo.write("target/debug/app", "built\n");
        repo.write("target/debug/app.log", "built\n");
        let status = read_with_ignored(&test_repo::git(), repo.path()).unwrap();
        assert!(status.entries.is_empty());
        assert_eq!(status.ignored, [".env", "new/two\nlines.log", "target/"]);
        assert!(status_of(&repo).ignored.is_empty());
    }

    #[test]
    fn a_staged_rename_has_both_names() {
        let repo = TestRepo::with_a_commit();
        repo.git(&["mv", "README.md", "READ ME.md"]);
        let status = status_of(&repo);
        assert_eq!(status.entries.len(), 1);
        assert_eq!(status.entries[0].path, "READ ME.md");
        assert_eq!(status.entries[0].old_path.as_deref(), Some("README.md"));
    }

    #[test]
    fn a_file_in_a_conflict_is_conflicted() {
        let repo = TestRepo::with_a_conflict_in("README.md");
        assert_eq!(paths(&status_of(&repo)), [("README.md", Kind::Conflicted)]);
    }

    #[test]
    fn a_dirty_submodule_is_one_entry() {
        let repo = TestRepo::with_a_submodule("mod");
        assert!(status_of(&repo).entries.is_empty());
        repo.write("mod/README.md", "# changed\n");
        assert_eq!(paths(&status_of(&repo)), [("mod", Kind::Tracked)]);
    }

    #[test]
    fn a_file_in_place_of_a_submodule_is_a_change_of_type() {
        let repo = TestRepo::with_a_submodule("mod");
        fs::remove_dir_all(repo.path().join("mod")).unwrap();
        repo.write("mod", "a file\n");
        let status = status_of(&repo);
        assert_eq!(paths(&status), [("mod", Kind::Tracked)]);
        assert!(status.entries[0].state.starts_with(".T "));
    }

    #[test]
    fn a_file_in_place_of_the_folder_above_a_submodule_can_be_read() {
        let repo = TestRepo::with_a_submodule("libs/net");
        fs::remove_dir_all(repo.path().join("libs")).unwrap();
        repo.write("libs", "a file\n");
        assert_eq!(
            paths(&status_of(&repo)),
            [("libs/net", Kind::Tracked), ("libs", Kind::Untracked)]
        );
    }
}
