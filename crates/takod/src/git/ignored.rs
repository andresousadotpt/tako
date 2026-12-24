use std::path::Path;

use super::fields::{self, Fields};
use super::{Extra, Git, GitError};

const ARGS: [&str; 3] = ["check-ignore", "-z", "--stdin"];

const IGNORES_NONE: i32 = 1;

pub fn ignores_all(git: &Git, worktree: &Path, paths: &[&str]) -> bool {
    ignored(git, worktree, paths).is_ok_and(|ignored| ignored.len() == paths.len())
}

pub fn ignored(git: &Git, worktree: &Path, paths: &[&str]) -> Result<Vec<String>, GitError> {
    let extra = Extra {
        input: Some(fields::joined(paths.iter().copied())),
        ..Extra::default()
    };
    match git.read_with(worktree, &ARGS, extra) {
        Ok(printed) => Ok(Fields::new(&printed).collect()),
        Err(GitError::Failed {
            exit: Some(IGNORES_NONE),
            ..
        }) => Ok(Vec::new()),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_repo::{self, TestRepo};

    fn repo() -> TestRepo {
        let repo = TestRepo::new();
        repo.write(".gitignore", "target/\n*.log\n");
        repo.write("kept.log", "tracked\n");
        repo.git(&["add", "--force", "kept.log"]);
        repo.commit("First");
        repo.write("target/debug/app", "built\n");
        repo
    }

    fn ignores(repo: &TestRepo, paths: &[&str]) -> bool {
        ignores_all(&test_repo::git(), repo.path(), paths)
    }

    #[test]
    fn ignores_what_gitignore_matches() {
        let repo = repo();
        assert!(ignores(&repo, &["target/debug/app", "new\nname.log"]));
    }

    #[test]
    fn one_other_path_counts() {
        let repo = repo();
        assert!(!ignores(&repo, &["target/debug/app", "src/main.rs"]));
        assert!(!ignores(&repo, &["src/main.rs"]));
    }

    #[test]
    fn says_which_ones_git_ignores() {
        let repo = repo();
        let ask = |folder: &Path, paths: &[&str]| ignored(&test_repo::git(), folder, paths);
        let some = ask(repo.path(), &["src/main.rs", "target/app"]).unwrap();
        assert_eq!(some, ["target/app"]);
        assert!(ask(repo.path(), &["src/main.rs"]).unwrap().is_empty());
        let no_repo = tempfile::tempdir().unwrap();
        assert!(ask(no_repo.path(), &["src/main.rs"]).is_err());
    }

    #[test]
    fn a_tracked_file_counts_even_when_a_pattern_matches_it() {
        assert!(!ignores(&repo(), &["kept.log"]));
    }
}
