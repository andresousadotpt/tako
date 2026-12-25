use std::collections::BTreeMap;
use std::fs::OpenOptions;
use std::io::{self, Read};
use std::ops::Range;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use tako_protocol::worktree::FileStatus;

use super::file_diff::MAX_FILE_BYTES;
use super::reading::{File, Reading};
use super::story_inputs::Before;
use crate::git::changes::Change;
use crate::git::patch::{self, Since};
use crate::git::{Git, GitError};
use crate::story::names::{Grammar, Names, NamesByPath, Source, count_users};

const LIMITS: Limits = Limits {
    files: 1_000,
    time: Duration::from_millis(500),
};

const IN_COMMITS: Limits = Limits {
    files: 1_000,
    time: Duration::from_secs(2),
};

const EVERY_LINE: Range<usize> = 0..usize::MAX;

#[derive(Debug, Clone, Copy)]
struct Limits {
    files: usize,
    time: Duration,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StoryNames {
    pub users: BTreeMap<String, usize>,
    read: BTreeMap<String, Option<Arc<Names>>>,
}

impl StoryNames {
    pub fn with_users(users: BTreeMap<String, usize>) -> StoryNames {
        StoryNames {
            users,
            read: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Span<'a> {
    pub base: &'a str,
    pub until: Option<&'a str>,
}

type LinesByPath = BTreeMap<String, Vec<Range<usize>>>;

struct Unread<'a> {
    change: &'a Change,
    grammar: Grammar,
}

pub fn read(
    git: &Git,
    worktree: &Path,
    base: &str,
    reading: &Reading,
    before: Option<&Before>,
) -> StoryNames {
    read_within(LIMITS, git, worktree, base, reading, before)
}

fn read_within(
    limits: Limits,
    git: &Git,
    worktree: &Path,
    base: &str,
    reading: &Reading,
    before: Option<&Before>,
) -> StoryNames {
    let mut read = before.map_or_else(BTreeMap::new, |before| still_true(reading, before));
    let unread: Vec<Unread> = reading
        .files
        .iter()
        .filter(|(path, _)| !read.contains_key(*path))
        .filter_map(|(_, file)| Unread::of(file))
        .collect();
    let next = &unread[..unread.len().min(limits.files)];
    let span = Span { base, until: None };
    match changed_lines(git, worktree, span, next, limits.time) {
        Ok(changed_lines) => {
            let text_of = |path: &str| text_on_disk(&worktree.join(path)).ok();
            read.extend(names_within(limits.time, next, text_of, &changed_lines));
        }
        Err(error) => {
            tracing::warn!(%error, worktree = %worktree.display(), "can't read the changed lines for a diff story");
        }
    }
    let is_complete = unread
        .iter()
        .all(|file| read.contains_key(&file.change.path));
    StoryNames {
        users: if is_complete {
            count_users(&names_by_path(&read))
        } else {
            BTreeMap::new()
        },
        read,
    }
}

pub fn in_commits(
    git: &Git,
    folder: &Path,
    span: Span,
    reading: &Reading,
    texts: &BTreeMap<String, String>,
) -> StoryNames {
    let files: Vec<Unread> = reading
        .files
        .iter()
        .filter(|(path, _)| texts.contains_key(*path))
        .filter_map(|(_, file)| Unread::in_a_known_language(file))
        .collect();
    if files.len() > IN_COMMITS.files {
        return StoryNames::default();
    }
    let changed_lines = match changed_lines(git, folder, span, &files, IN_COMMITS.time) {
        Ok(changed_lines) => changed_lines,
        Err(error) => {
            tracing::warn!(%error, "can't read the changed lines of a pull request");
            return StoryNames::default();
        }
    };
    let text_of = |path: &str| texts.get(path).cloned();
    let read = names_within(IN_COMMITS.time, &files, text_of, &changed_lines);
    let is_complete = read.len() == files.len();
    let users = is_complete.then(|| count_users(&names_by_path(&read)));
    StoryNames::with_users(users.unwrap_or_default())
}

fn still_true(reading: &Reading, before: &Before) -> BTreeMap<String, Option<Arc<Names>>> {
    let names = before.inputs.names.read.iter();
    names
        .filter(|(path, _)| {
            let file = reading.files.get(*path);
            file.is_some() && file == before.reading.files.get(*path)
        })
        .map(|(path, names)| (path.clone(), names.clone()))
        .collect()
}

impl Unread<'_> {
    fn of(file: &File) -> Option<Unread<'_>> {
        let is_small = file.on_disk?.is_file_up_to(MAX_FILE_BYTES);
        Unread::in_a_known_language(file).filter(|_| is_small)
    }

    fn in_a_known_language(file: &File) -> Option<Unread<'_>> {
        Some(Unread {
            change: &file.change,
            grammar: Grammar::of(&file.change.path)?,
        })
    }

    fn names(
        &self,
        text_of: &impl Fn(&str) -> Option<String>,
        changed_lines: &LinesByPath,
        is_time_over: &dyn Fn() -> bool,
    ) -> Option<Names> {
        let path = &self.change.path;
        let text = text_of(path)?;
        let source = Source {
            text: &text,
            changed_lines: changed_lines.get(path).map_or(&[], Vec::as_slice),
        };
        self.grammar.names(&source, is_time_over)
    }
}

fn names_within(
    limit: Duration,
    files: &[Unread],
    text_of: impl Fn(&str) -> Option<String>,
    changed_lines: &LinesByPath,
) -> BTreeMap<String, Option<Arc<Names>>> {
    let started = Instant::now();
    let is_time_over = || started.elapsed() >= limit;
    let mut read = BTreeMap::new();
    for file in files {
        let names = file.names(&text_of, changed_lines, &is_time_over);
        let had_all_the_time = read.is_empty();
        if is_time_over() && names.is_none() && !had_all_the_time {
            break;
        }
        read.insert(file.change.path.clone(), names.map(Arc::new));
    }
    read
}

fn changed_lines(
    git: &Git,
    folder: &Path,
    span: Span,
    files: &[Unread],
    limit: Duration,
) -> Result<LinesByPath, GitError> {
    let (added, edited): (Vec<&Change>, Vec<&Change>) = files
        .iter()
        .map(|file| file.change)
        .filter(|change| change.status == FileStatus::Added || change.added > 0)
        .partition(|change| change.status == FileStatus::Added);
    let mut lines: LinesByPath = added
        .into_iter()
        .map(|change| (change.path.clone(), vec![EVERY_LINE]))
        .collect();
    if edited.is_empty() {
        return Ok(lines);
    }
    let renamed = edited.iter().filter(|change| change.old_path.is_some());
    let on_disk_only = renamed.filter(|_| span.until.is_none());
    let new_files: Vec<&str> = on_disk_only.map(|change| change.path.as_str()).collect();
    let only: Vec<&str> = edited
        .iter()
        .flat_map(|change| [&change.path].into_iter().chain(&change.old_path))
        .map(String::as_str)
        .collect();
    let since = Since {
        commit: span.base,
        until: span.until,
        new_files: &new_files,
        only: &only,
    };
    for added in patch::added_since(git, folder, &since, limit)? {
        let rows = added.rows();
        lines.entry(added.path).or_default().push(rows);
    }
    Ok(lines)
}

fn text_on_disk(path: &Path) -> io::Result<String> {
    let mut text = String::new();
    OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?
        .take(MAX_FILE_BYTES)
        .read_to_string(&mut text)?;
    Ok(text)
}

fn names_by_path(read: &BTreeMap<String, Option<Arc<Names>>>) -> NamesByPath<'_> {
    read.iter()
        .filter_map(|(path, names)| Some((path.as_str(), names.as_deref()?)))
        .collect()
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use std::fs;
    use std::os::unix::fs::symlink;

    use super::super::reading;
    use super::super::story_inputs::StoryInputs;
    use super::super::test_worktree::TestWorktree;
    use super::*;
    use crate::git::test_repo::{self, TestRepo};

    const NO_LIMITS: Limits = Limits {
        files: usize::MAX,
        time: Duration::from_secs(60),
    };
    const NO_TIME: Limits = Limits {
        time: Duration::ZERO,
        ..NO_LIMITS
    };
    const DEFINES_RETRY: &str = "fn retry() {}\n";
    const USES_RETRY: &str = "fn main() { retry(); }\n";

    struct ReadBefore {
        reading: Reading,
        inputs: StoryInputs,
    }

    impl ReadBefore {
        fn after(
            setup: &TestWorktree,
            before: Option<&ReadBefore>,
            limits: Limits,
            base: &str,
        ) -> ReadBefore {
            let git = test_repo::git();
            let reading = reading::read(&git, setup.path(), &setup.removal.base).unwrap();
            let before = before.map(|before| Before {
                reading: &before.reading,
                inputs: &before.inputs,
            });
            let mut inputs = StoryInputs::default();
            inputs.names = read_within(limits, &git, setup.path(), base, &reading, before.as_ref());
            ReadBefore { reading, inputs }
        }

        fn users(&self) -> Vec<(&str, usize)> {
            let users = self.inputs.names.users.iter();
            users.map(|(path, users)| (path.as_str(), *users)).collect()
        }

        fn names(&self, path: &str) -> Option<&Arc<Names>> {
            self.inputs.names.read.get(path)?.as_ref()
        }
    }

    fn read_after(setup: &TestWorktree, before: Option<&ReadBefore>, limits: Limits) -> ReadBefore {
        ReadBefore::after(setup, before, limits, &setup.removal.base)
    }

    fn worktree_with(files: &[(&str, &str)]) -> TestWorktree {
        let repo = TestRepo::with_a_commit();
        for (path, text) in files {
            repo.write(path, text);
        }
        repo.commit("Second");
        TestWorktree::of(repo)
    }

    #[test]
    fn counts_the_changed_files_that_use_a_new_name() {
        let setup = worktree_with(&[
            ("client.rs", "fn send() {}\n"),
            ("same.rs", USES_RETRY),
            ("index.rs", "fn main() { send(); }\n"),
        ]);
        setup.write("client.rs", "fn send() {}\nfn retry() {}\n");
        setup.write("index.rs", "fn main() { send(); retry(); }\n");
        setup.write("new.rs", "fn list() { send(); }\n");
        let read = read_after(&setup, None, NO_LIMITS);
        assert_eq!(read.users(), [("client.rs", 1)]);
        setup.commit("Third");
        assert_eq!(
            read_after(&setup, None, NO_LIMITS).users(),
            [("client.rs", 1)]
        );
    }

    #[test]
    fn a_use_in_an_unchanged_line_doesnt_count() {
        let setup = worktree_with(&[("client.rs", "fn send() {}\n"), ("index.rs", USES_RETRY)]);
        setup.write("client.rs", DEFINES_RETRY);
        setup.write("index.rs", &format!("{USES_RETRY}fn list() {{}}\n"));
        assert!(read_after(&setup, None, NO_LIMITS).users().is_empty());
    }

    #[test]
    fn a_renamed_file_defines_only_its_new_lines() {
        let old: String = (0..9).map(|n| format!("fn step{n}() {{}}\n")).collect();
        let setup = worktree_with(&[("old.rs", &old)]);
        fs::remove_file(setup.path().join("old.rs")).unwrap();
        setup.write("new.rs", &old);
        setup.write("index.rs", "fn main() { step1(); }\n");
        assert!(read_after(&setup, None, NO_LIMITS).users().is_empty());
        setup.write("new.rs", &format!("{old}{DEFINES_RETRY}"));
        setup.write("index.rs", "fn main() { step1(); retry(); }\n");
        let read = read_after(&setup, None, NO_LIMITS);
        assert_eq!(
            read.reading.files["new.rs"].change.status,
            FileStatus::Renamed
        );
        assert_eq!(read.users(), [("new.rs", 1)]);
        let names = read.names("new.rs").unwrap();
        assert_eq!(names.defined_in_changed_lines.len(), 1);
    }

    #[test]
    fn files_with_no_names_dont_stop_the_others() {
        let setup = worktree_with(&[("gone.rs", "struct Gone;\n")]);
        fs::remove_file(setup.path().join("gone.rs")).unwrap();
        setup.write("client.rs", DEFINES_RETRY);
        setup.write("index.rs", USES_RETRY);
        setup.write("notes.md", "retry()\n");
        setup.write("null.rs", "\0\0retry\0\n");
        fs::write(setup.path().join("latin.rs"), b"fn retry() {} \xe9\n").unwrap();
        symlink("client.rs", setup.path().join("link.rs")).unwrap();
        let read = read_after(&setup, None, NO_LIMITS);
        assert_eq!(read.users(), [("client.rs", 1)]);
        assert!(read.inputs.names.read["latin.rs"].is_none());
        for path in ["gone.rs", "notes.md", "link.rs"] {
            assert!(!read.inputs.names.read.contains_key(path), "{path}");
        }
    }

    #[test]
    fn a_file_over_1_mb_isnt_read() {
        let setup = TestWorktree::new();
        let limit = usize::try_from(MAX_FILE_BYTES).unwrap();
        let of_size = |size: usize| {
            let rest = "\n".repeat(size - DEFINES_RETRY.len());
            format!("{DEFINES_RETRY}{rest}")
        };
        setup.write("index.rs", USES_RETRY);
        setup.write("big.rs", &of_size(limit + 1));
        let first = read_after(&setup, None, NO_LIMITS);
        assert!(first.users().is_empty());
        setup.write("big.rs", &of_size(limit));
        let second = read_after(&setup, Some(&first), NO_LIMITS);
        assert_eq!(second.users(), [("big.rs", 1)]);
    }

    #[test]
    fn only_a_file_that_changed_is_read_again() {
        let setup = TestWorktree::new();
        setup.write("client.rs", DEFINES_RETRY);
        setup.write("index.rs", USES_RETRY);
        setup.write("list.rs", USES_RETRY);
        let first = read_after(&setup, None, NO_LIMITS);
        assert_eq!(first.users(), [("client.rs", 2)]);
        setup.write("index.rs", "fn main() {}\n");
        fs::remove_file(setup.path().join("list.rs")).unwrap();
        let second = read_after(&setup, Some(&first), NO_LIMITS);
        assert!(second.users().is_empty());
        assert!(!second.inputs.names.read.contains_key("list.rs"));
        let is_kept =
            |path: &str| Arc::ptr_eq(first.names(path).unwrap(), second.names(path).unwrap());
        assert!(is_kept("client.rs"));
        assert!(!is_kept("index.rs"));
    }

    #[test]
    fn too_many_files_wait_for_the_next_read() {
        let setup = TestWorktree::new();
        setup.write("client.rs", DEFINES_RETRY);
        setup.write("index.rs", USES_RETRY);
        setup.write("list.rs", USES_RETRY);
        let limits = Limits {
            files: 2,
            ..NO_LIMITS
        };
        let first = read_after(&setup, None, limits);
        assert_eq!(first.inputs.names.read.len(), 2);
        assert!(first.users().is_empty());
        let second = read_after(&setup, Some(&first), limits);
        assert_eq!(second.users(), [("client.rs", 2)]);
    }

    #[test]
    fn files_wait_for_the_next_read_when_the_time_is_over() {
        let setup = TestWorktree::new();
        setup.write("a.rs", "fn a() {}\n");
        setup.write("client.rs", DEFINES_RETRY);
        setup.write("index.rs", USES_RETRY);
        let first = read_after(&setup, None, NO_TIME);
        assert!(first.users().is_empty());
        assert_eq!(first.inputs.names.read.len(), 1);
        assert!(first.inputs.names.read["a.rs"].is_none());
        let second = read_after(&setup, Some(&first), NO_LIMITS);
        assert_eq!(second.users(), [("client.rs", 1)]);
        assert!(second.inputs.names.read["a.rs"].is_none());
    }

    #[test]
    fn a_slow_or_failing_git_waits_for_the_next_read() {
        let setup = worktree_with(&[("client.rs", "fn send() {}\n")]);
        setup.write("client.rs", DEFINES_RETRY);
        setup.write("index.rs", USES_RETRY);
        let slow = read_after(&setup, None, NO_TIME);
        let failing = ReadBefore::after(&setup, None, NO_LIMITS, "no-such-commit");
        for first in [slow, failing] {
            assert_eq!(first.inputs.names, StoryNames::default());
            let second = read_after(&setup, Some(&first), NO_LIMITS);
            assert_eq!(second.users(), [("client.rs", 1)]);
        }
    }
}
