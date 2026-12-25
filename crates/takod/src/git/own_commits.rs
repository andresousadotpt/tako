use std::collections::HashSet;
use std::path::Path;

use super::{Git, GitError};

const MAKES_A_COMMIT: [&str; 9] = [
    "commit",
    "cherry-pick",
    "revert",
    "am",
    "(pick)",
    "(continue)",
    "(squash)",
    "(fixup)",
    "(reword)",
];

pub fn has_any(
    git: &Git,
    worktree: &Path,
    started_from: &str,
    head: &str,
) -> Result<bool, GitError> {
    if head == started_from {
        return Ok(false);
    }
    let made_here = made_here(git, worktree)?;
    let since = ["rev-list", head, "--not", started_from, "--"];
    let since = git.read_lines(worktree, &since)?.unwrap_or_default();
    Ok(since.iter().any(|commit| made_here.contains(commit)))
}

fn made_here(git: &Git, worktree: &Path) -> Result<HashSet<String>, GitError> {
    let moves_of_the_head = [
        "log",
        "--walk-reflogs",
        "--no-show-signature",
        "--format=%H %gs",
        "HEAD",
        "--",
    ];
    let moves = git.read_lines(worktree, &moves_of_the_head)?;
    Ok(moves
        .unwrap_or_default()
        .iter()
        .filter_map(|line| line.split_once(' '))
        .filter(|(_, what)| made_a_commit(what))
        .map(|(commit, _)| commit.to_string())
        .collect())
}

fn made_a_commit(what: &str) -> bool {
    let action = what.split(':').next().unwrap_or_default();
    action.split(' ').any(|word| MAKES_A_COMMIT.contains(&word))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_repo::{self, TestRepo};

    struct Branch {
        repo: TestRepo,
        started_from: String,
    }

    impl Branch {
        fn behind_the_base() -> Branch {
            let repo = TestRepo::with_your_name();
            let started_from = repo.git(&["rev-parse", "HEAD"]);
            let branch = Branch { repo, started_from };
            branch.repo.git(&["branch", "work"]);
            branch.commit_on_the_base("theirs.txt");
            let worktree = branch.worktree();
            let path = worktree.to_string_lossy();
            branch.repo.git(&["worktree", "add", "-q", &path, "work"]);
            branch
        }

        fn worktree(&self) -> std::path::PathBuf {
            self.repo.path().join(".git/work")
        }

        fn commit_on_the_base(&self, name: &str) {
            self.repo.write(name, "theirs\n");
            self.repo.commit(name);
        }

        fn git(&self, args: &[&str]) -> String {
            test_repo::git_in(&self.worktree(), args)
        }

        fn commit(&self) {
            std::fs::write(self.worktree().join("mine.txt"), "mine\n").unwrap();
            self.git(&["add", "mine.txt"]);
            self.git(&["commit", "-q", "-m", "Mine: one"]);
        }

        fn has_own_commits(&self) -> bool {
            let head = self.git(&["rev-parse", "HEAD"]);
            let git = test_repo::git();
            has_any(&git, &self.worktree(), &self.started_from, &head).unwrap()
        }
    }

    #[test]
    fn a_branch_that_only_took_in_the_base_has_none() {
        let branch = Branch::behind_the_base();
        assert!(!branch.has_own_commits());
        branch.git(&["merge", "-q", "--ff-only", "main"]);
        assert!(!branch.has_own_commits());
        branch.commit_on_the_base("more.txt");
        branch.git(&["rebase", "-q", "main"]);
        assert!(!branch.has_own_commits());
    }

    #[test]
    fn a_commit_counts_also_after_a_rebase_and_a_merge() {
        let branch = Branch::behind_the_base();
        branch.commit();
        assert!(branch.has_own_commits());
        branch.git(&["rebase", "-q", "main"]);
        assert!(branch.has_own_commits());
        branch.repo.git(&["merge", "-q", "--ff-only", "work"]);
        assert!(branch.has_own_commits());
    }

    #[test]
    fn a_commit_you_dropped_doesnt_count() {
        let branch = Branch::behind_the_base();
        branch.commit();
        branch.git(&["reset", "-q", "--hard", "main"]);
        assert!(!branch.has_own_commits());
    }
}
