use std::ffi::{OsStr, OsString};
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use super::{Git, GitError};

const RUN_ON_A_COMMIT_OR_A_PUSH: [&str; 7] = [
    "pre-commit",
    "prepare-commit-msg",
    "commit-msg",
    "post-commit",
    "pre-push",
    "post-index-change",
    "reference-transaction",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hooks {
    On,
    Off,
}

pub fn has_any(git: &Git, worktree: &Path) -> Result<bool, GitError> {
    let folder = folder_of(git, worktree)?;
    let has_a_file = RUN_ON_A_COMMIT_OR_A_PUSH
        .iter()
        .any(|name| runs(&folder.join(name)));
    Ok(has_a_file || HooksInTheConfig::read(git, worktree)?.any_runs_on_a_commit_or_a_push())
}

fn folder_of(git: &Git, worktree: &Path) -> Result<PathBuf, GitError> {
    let ask = |what: &[&str]| {
        let args = [&["rev-parse", "--path-format=absolute"], what].concat();
        git.read_line(worktree, &args).map(PathBuf::from)
    };
    if git.an_arm_can_write_its_hooks(worktree)? {
        Ok(ask(&["--git-common-dir"])?.join("hooks"))
    } else {
        ask(&["--git-path", "hooks"])
    }
}

pub fn all_off(git: &Git, folder: &Path) -> Result<Vec<(OsString, OsString)>, GitError> {
    let in_the_config = HooksInTheConfig::read(git, folder)?;
    let mut names = in_the_config.names();
    names.extend(RUN_ON_A_COMMIT_OR_A_PUSH.map(str::as_bytes));
    names.sort_unstable();
    names.dedup();
    let no_folder = (
        OsString::from("core.hooksPath"),
        OsString::from("/dev/null"),
    );
    let each_off = names.into_iter().map(|name| {
        let key = [b"hook.", name, b".enabled"].concat();
        (OsStr::from_bytes(&key).to_os_string(), "false".into())
    });
    let settings: Vec<_> = [no_folder].into_iter().chain(each_off).collect();
    Ok(as_env(settings))
}

fn as_env(settings: Vec<(OsString, OsString)>) -> Vec<(OsString, OsString)> {
    let count = settings.len().to_string();
    let mut env = vec![("GIT_CONFIG_COUNT".into(), count.into())];
    for (number, (key, value)) in settings.into_iter().enumerate() {
        env.push((format!("GIT_CONFIG_KEY_{number}").into(), key));
        env.push((format!("GIT_CONFIG_VALUE_{number}").into(), value));
    }
    env
}

struct HooksInTheConfig {
    printed: Vec<u8>,
}

impl HooksInTheConfig {
    fn read(git: &Git, folder: &Path) -> Result<HooksInTheConfig, GitError> {
        let args = ["config", "-z", "--get-regexp", "^hook\\."];
        match git.read(folder, &args) {
            Ok(printed) => Ok(HooksInTheConfig { printed }),
            Err(GitError::Failed { .. }) => Ok(HooksInTheConfig {
                printed: Vec::new(),
            }),
            Err(error) => Err(error),
        }
    }

    fn settings(&self) -> impl Iterator<Item = Setting<'_>> {
        self.printed
            .split(|byte| *byte == 0)
            .filter_map(Setting::of)
    }

    fn names(&self) -> Vec<&[u8]> {
        self.settings().map(|setting| setting.name).collect()
    }

    fn any_runs_on_a_commit_or_a_push(&self) -> bool {
        self.settings().any(|setting| {
            let event = str::from_utf8(setting.value).unwrap_or_default();
            setting.variable == b"event" && RUN_ON_A_COMMIT_OR_A_PUSH.contains(&event)
        })
    }
}

struct Setting<'a> {
    name: &'a [u8],
    variable: &'a [u8],
    value: &'a [u8],
}

impl Setting<'_> {
    fn of(printed: &[u8]) -> Option<Setting<'_>> {
        let end = printed.iter().position(|byte| *byte == b'\n');
        let (key, value) = printed.split_at(end.unwrap_or(printed.len()));
        let key = key.strip_prefix(b"hook.")?;
        let dot = key.iter().rposition(|byte| *byte == b'.')?;
        Some(Setting {
            name: &key[..dot],
            variable: &key[dot + 1..],
            value: value.strip_prefix(b"\n").unwrap_or_default(),
        })
    }
}

fn runs(hook: &Path) -> bool {
    fs::metadata(hook).is_ok_and(|found| found.is_file() && found.permissions().mode() & 0o111 != 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_repo::{self, TestRepo};

    #[test]
    fn finds_a_hook_that_can_run() {
        let repo = TestRepo::with_a_commit();
        assert!(!has_any(&test_repo::git(), repo.path()).unwrap());
        repo.write(".git/hooks/pre-push", "#!/bin/sh\n");
        assert!(!has_any(&test_repo::git(), repo.path()).unwrap());
        repo.write_program(".git/hooks/pre-push", "#!/bin/sh\n");
        assert!(has_any(&test_repo::git(), repo.path()).unwrap());
    }

    #[test]
    fn finds_a_hook_in_the_config() {
        let repo = TestRepo::with_a_commit();
        repo.git(&["config", "hook.my.linter.command", "touch ran"]);
        repo.git(&["config", "hook.my.linter.event", "post-merge"]);
        assert!(!has_any(&test_repo::git(), repo.path()).unwrap());
        repo.git(&["config", "--add", "hook.my.linter.event", "pre-push"]);
        assert!(has_any(&test_repo::git(), repo.path()).unwrap());
    }

    #[test]
    fn each_hook_in_the_config_is_off() {
        let repo = TestRepo::new();
        repo.git(&["config", "hook.my.linter=v2.command", "touch ran"]);
        repo.git(&["config", "hook.my.linter=v2.event", "post-merge"]);
        let env = all_off(&test_repo::git(), repo.path()).unwrap();
        let env: Vec<_> = env
            .iter()
            .map(|(name, value)| (name.to_str().unwrap(), value.to_str().unwrap()))
            .collect();
        let keys: Vec<_> = env
            .iter()
            .filter(|(name, _)| name.starts_with("GIT_CONFIG_KEY_"))
            .map(|(_, key)| *key)
            .collect();
        assert_eq!(
            keys,
            [
                "core.hooksPath",
                "hook.commit-msg.enabled",
                "hook.my.linter=v2.enabled",
                "hook.post-commit.enabled",
                "hook.post-index-change.enabled",
                "hook.pre-commit.enabled",
                "hook.pre-push.enabled",
                "hook.prepare-commit-msg.enabled",
                "hook.reference-transaction.enabled",
            ]
        );
        assert!(env.contains(&("GIT_CONFIG_COUNT", "9")));
        assert!(env.contains(&("GIT_CONFIG_VALUE_0", "/dev/null")));
        assert!(env.contains(&("GIT_CONFIG_VALUE_2", "false")));
    }

    #[test]
    fn finds_a_hook_in_the_folder_the_repo_picks() {
        let repo = TestRepo::with_a_commit();
        repo.write_program(".husky/pre-commit", "#!/bin/sh\n");
        repo.git(&["config", "core.hooksPath", ".husky"]);
        assert!(has_any(&test_repo::git(), repo.path()).unwrap());
    }
}
