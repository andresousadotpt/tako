use std::fs;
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
    fn finds_a_hook_in_the_folder_the_repo_picks() {
        let repo = TestRepo::with_a_commit();
        repo.write_program(".husky/pre-commit", "#!/bin/sh\n");
        repo.git(&["config", "core.hooksPath", ".husky"]);
        assert!(has_any(&test_repo::git(), repo.path()).unwrap());
    }
}
