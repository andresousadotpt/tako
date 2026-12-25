use std::fs;
use std::iter;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use super::{Git, GitError};

const OFF: [&str; 2] = ["-c", "core.hooksPath=/dev/null"];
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

impl Hooks {
    pub fn options(self) -> &'static [&'static str] {
        match self {
            Hooks::On => &[],
            Hooks::Off => &OFF,
        }
    }
}

pub fn has_any(git: &Git, worktree: &Path) -> Result<bool, GitError> {
    let args = ["rev-parse", "--path-format=absolute", "--git-path", "hooks"];
    let folder = PathBuf::from(git.read_line(worktree, &args)?);
    Ok(RUN_ON_A_COMMIT_OR_A_PUSH
        .iter()
        .any(|name| runs(&folder.join(name))))
}

pub fn set_in_the_config_off(git: &Git, folder: &Path) -> Result<Vec<(String, String)>, GitError> {
    let args = ["config", "-z", "--name-only", "--get-regexp", "^hook\\."];
    let printed = match git.read(folder, &args) {
        Ok(printed) => printed,
        Err(GitError::Failed { .. }) => Vec::new(),
        Err(error) => return Err(error),
    };
    let printed = String::from_utf8_lossy(&printed);
    let mut names: Vec<&str> = printed
        .split('\0')
        .filter_map(|key| Some(key.strip_prefix("hook.")?.rsplit_once('.')?.0))
        .chain(["reference-transaction"])
        .collect();
    names.sort_unstable();
    names.dedup();
    let count = ("GIT_CONFIG_COUNT".to_string(), names.len().to_string());
    let settings = names.iter().enumerate().flat_map(|(number, name)| {
        [
            (
                format!("GIT_CONFIG_KEY_{number}"),
                format!("hook.{name}.enabled"),
            ),
            (format!("GIT_CONFIG_VALUE_{number}"), "false".to_string()),
        ]
    });
    Ok(iter::once(count).chain(settings).collect())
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
    fn each_hook_in_the_config_is_off() {
        let repo = TestRepo::new();
        repo.git(&["config", "hook.my.linter.command", "touch ran"]);
        repo.git(&["config", "hook.my.linter.event", "reference-transaction"]);
        let env = set_in_the_config_off(&test_repo::git(), repo.path()).unwrap();
        let env: Vec<_> = env
            .iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect();
        assert_eq!(
            env,
            [
                "GIT_CONFIG_COUNT=2",
                "GIT_CONFIG_KEY_0=hook.my.linter.enabled",
                "GIT_CONFIG_VALUE_0=false",
                "GIT_CONFIG_KEY_1=hook.reference-transaction.enabled",
                "GIT_CONFIG_VALUE_1=false",
            ]
        );
    }

    #[test]
    fn finds_a_hook_in_the_folder_the_repo_picks() {
        let repo = TestRepo::with_a_commit();
        repo.write_program(".husky/pre-commit", "#!/bin/sh\n");
        repo.git(&["config", "core.hooksPath", ".husky"]);
        assert!(has_any(&test_repo::git(), repo.path()).unwrap());
    }
}
