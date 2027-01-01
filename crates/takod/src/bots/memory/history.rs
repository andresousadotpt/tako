use std::path::Path;

use tako_protocol::bot::MemoryDid;

use crate::git::hooks::Hooks;
use crate::git::{Git, GitError, LOCAL_LIMIT};

const GIT_FOLDER: &str = ".git";
const ALL_BUT_THE_RUNS: [&str; 5] = ["add", "--all", "--", ".", ":(exclude)episodes"];
const TAKO: [&str; 4] = [
    "-c",
    "user.name=tako",
    "-c",
    "user.email=tako@localhost.invalid",
];

const MOST_CHANGES: &str = "--max-count=200";
const WAITS: &str = "Wait to";
const FACTS: &str = "facts/";
const ONLY_FACTS: [&str; 3] = ["--", "facts", "waiting"];
const MARKDOWN: &str = ".md";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Did {
    Save,
    Change,
    Forget,
    Keep,
    Drop,
    TidyUp,
    Undo,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Past {
    pub id: String,
    pub when: String,
    pub did: Did,
    pub about: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangedFile {
    pub path: String,
    pub before: Option<String>,
    pub after: Option<String>,
}

impl Did {
    const ALL: [Did; 7] = [
        Did::Save,
        Did::Change,
        Did::Forget,
        Did::Keep,
        Did::Drop,
        Did::TidyUp,
        Did::Undo,
    ];

    fn verb(self) -> &'static str {
        match self {
            Did::Save => "Save",
            Did::Change => "Change",
            Did::Forget => "Forget",
            Did::Keep => "Keep",
            Did::Drop => "Drop",
            Did::TidyUp => "Tidy up",
            Did::Undo => "Undo",
        }
    }

    pub fn subject(self, about: &str) -> String {
        format!("{} \"{about}\"", self.verb())
    }

    pub fn waits(self, about: &str) -> String {
        format!("{WAITS} {} \"{about}\"", self.verb().to_lowercase())
    }

    pub fn shown(self) -> MemoryDid {
        match self {
            Did::Save => MemoryDid::Saved,
            Did::Change => MemoryDid::Changed,
            Did::Forget => MemoryDid::Forgot,
            Did::Keep => MemoryDid::Kept,
            Did::Drop => MemoryDid::Dropped,
            Did::TidyUp => MemoryDid::TidiedUp,
            Did::Undo => MemoryDid::TookBack,
        }
    }

    fn read(subject: &str) -> Option<(Did, String)> {
        Did::ALL.into_iter().find_map(|did| {
            let about = subject.strip_prefix(did.verb())?.trim();
            let about = about.strip_prefix('"')?.strip_suffix('"')?;
            Some((did, about.to_string()))
        })
    }
}

impl ChangedFile {
    pub fn fact_name(&self) -> Option<String> {
        let name = self.path.strip_prefix(FACTS)?.strip_suffix(MARKDOWN)?;
        Some(name.to_string())
    }
}

pub fn all(git: &Git, folder: &Path) -> Result<Vec<Past>, GitError> {
    let Some(git) = its_git(git, folder)? else {
        return Ok(Vec::new());
    };
    let log = ["log", "-z", MOST_CHANGES, "--format=%H%n%aI%n%s"];
    let log = git.read(folder, &[&log[..], &ONLY_FACTS[..]].concat())?;
    let log = String::from_utf8_lossy(&log);
    Ok(log.split('\0').filter_map(past).collect())
}

fn past(entry: &str) -> Option<Past> {
    let mut lines = entry.trim_start_matches('\n').lines();
    let (id, when, subject) = (lines.next()?, lines.next()?, lines.next()?);
    let (did, about) = Did::read(subject)?;
    Some(Past {
        id: id.to_string(),
        when: when.to_string(),
        did,
        about,
    })
}

pub fn files_of(git: &Git, folder: &Path, id: &str) -> Result<Vec<ChangedFile>, GitError> {
    let Some(git) = its_git(git, folder)? else {
        return Ok(Vec::new());
    };
    let changed = [
        "diff-tree",
        "--root",
        "-r",
        "-z",
        "--no-commit-id",
        "--no-renames",
        "--name-only",
        id,
    ];
    let changed = git.read(folder, &[&changed[..], &ONLY_FACTS[..]].concat())?;
    let changed = String::from_utf8_lossy(&changed);
    let paths = changed.split('\0').filter(|path| !path.is_empty());
    paths
        .map(|path| {
            Ok(ChangedFile {
                path: path.to_string(),
                before: text_at(&git, folder, &format!("{id}^:{path}"))?,
                after: text_at(&git, folder, &format!("{id}:{path}"))?,
            })
        })
        .collect()
}

fn text_at(git: &Git, folder: &Path, place: &str) -> Result<Option<String>, GitError> {
    match git.read(folder, &["cat-file", "blob", place]) {
        Ok(text) => Ok(Some(String::from_utf8_lossy(&text).into_owned())),
        Err(GitError::Failed { .. }) => Ok(None),
        Err(error) => Err(error),
    }
}

fn its_git(git: &Git, folder: &Path) -> Result<Option<Git>, GitError> {
    let store = folder.join(GIT_FOLDER);
    if !store.is_dir() {
        return Ok(None);
    }
    let git = git.clone().with_no_settings().with_no_network();
    let git = git.with_store(&store, folder);
    git.with_hooks(Hooks::Off, folder).map(Some)
}

pub fn changes_since_the_cleanup(git: &Git, folder: &Path) -> Result<usize, GitError> {
    let Some(git) = its_git(git, folder)? else {
        return Ok(0);
    };
    let subjects = git.read(folder, &["log", MOST_CHANGES, "--format=%s"])?;
    let subjects = String::from_utf8_lossy(&subjects);
    let changes = subjects.lines().filter_map(Did::read);
    Ok(changes.take_while(|(did, _)| *did != Did::TidyUp).count())
}

pub fn keep(git: &Git, folder: &Path, message: &str) -> Result<(), GitError> {
    let git = with_all_added(git, folder)?;
    let changed = git.read(folder, &["diff", "--cached", "--name-only", "-z"])?;
    if changed.is_empty() {
        return Ok(());
    }
    commit(&git, folder, message)
}

pub fn keep_also_empty(git: &Git, folder: &Path, message: &str) -> Result<(), GitError> {
    commit(&with_all_added(git, folder)?, folder, message)
}

fn with_all_added(git: &Git, folder: &Path) -> Result<Git, GitError> {
    let git = git.clone().with_no_settings().with_no_network();
    let store = folder.join(GIT_FOLDER);
    if !store.is_dir() {
        let init = ["init", "--quiet", "--template=", "--initial-branch=main"];
        git.read(folder, &init)?;
    }
    let git = git
        .with_store(&store, folder)
        .with_hooks(Hooks::Off, folder)?;
    git.write(folder, &ALL_BUT_THE_RUNS, LOCAL_LIMIT)?;
    Ok(git)
}

fn commit(git: &Git, folder: &Path, message: &str) -> Result<(), GitError> {
    let commit = [
        "commit",
        "--quiet",
        "--no-gpg-sign",
        "--allow-empty",
        "-m",
        message,
    ];
    git.write(folder, &[&TAKO[..], &commit[..]].concat(), LOCAL_LIMIT)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    use super::*;
    use crate::git::test_repo::{self, git_in};

    fn keep_in(folder: &Path, message: &str) {
        keep(&test_repo::git(), folder, message).unwrap();
    }

    #[test]
    fn each_change_is_one_commit_by_tako() {
        let folder = tempfile::tempdir().unwrap();
        let fact = folder.path().join("fact.md");
        fs::write(&fact, "one").unwrap();
        keep_in(folder.path(), "Save \"emails\"");
        fs::write(&fact, "two").unwrap();
        keep_in(folder.path(), "Change \"emails\"");
        keep_in(folder.path(), "Nothing");
        assert_eq!(
            git_in(folder.path(), &["log", "--format=%an %s"]),
            "tako Change \"emails\"\ntako Save \"emails\""
        );
    }

    #[test]
    fn a_run_isnt_in_the_history() {
        let folder = tempfile::tempdir().unwrap();
        fs::create_dir(folder.path().join("episodes")).unwrap();
        fs::write(folder.path().join("episodes/run.md"), "said").unwrap();
        fs::write(folder.path().join("fact.md"), "one").unwrap();
        keep_in(folder.path(), "Save");
        assert_eq!(git_in(folder.path(), &["ls-files"]), "fact.md");
        fs::write(folder.path().join("episodes/run.md"), "said more").unwrap();
        keep_in(folder.path(), "Nothing");
        assert_eq!(git_in(folder.path(), &["log", "--format=%s"]), "Save");
    }

    #[test]
    fn a_planted_hook_never_runs() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join("fact.md"), "one").unwrap();
        keep_in(folder.path(), "Save");
        let hooks = folder.path().join(".git/hooks");
        fs::create_dir_all(&hooks).unwrap();
        let hook = hooks.join("pre-commit");
        fs::write(&hook, "#!/bin/sh\ntouch ran\nexit 1\n").unwrap();
        fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
        fs::write(folder.path().join("fact.md"), "two").unwrap();
        keep_in(folder.path(), "Change");
        assert!(!folder.path().join("ran").exists());
        assert_eq!(git_in(folder.path(), &["rev-list", "--count", "HEAD"]), "2");
    }
}
