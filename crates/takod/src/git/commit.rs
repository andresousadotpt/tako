use std::path::Path;

use super::hooks::Hooks;
use super::staging;
use super::status::{self, Entry, Kind};
use super::{CHECKOUT_LIMIT, Git, GitError};

const BRANCHES: &str = "refs/heads/";

pub fn commit_all(
    git: &Git,
    worktree: &Path,
    message: &str,
    hooks: Hooks,
) -> Result<String, GitError> {
    let entries = status::read(git, worktree)?.entries;
    let writes = git.with_hooks(hooks, worktree)?;
    let write = |args: &[&str]| writes.write(worktree, args, CHECKOUT_LIMIT);
    if !has_a_conflict(&entries) && !entries.is_empty() {
        for step in staging::of_everything(&writes, worktree, &[])? {
            writes.write_input(worktree, &step.args, &step.input, CHECKOUT_LIMIT)?;
        }
    }
    if has_a_conflict(&entries) || has_staged_changes(git, worktree)? {
        write(&["commit", "--quiet", "-m", message])?;
    }
    head(git, worktree)
}

fn has_a_conflict(entries: &[Entry]) -> bool {
    entries.iter().any(|entry| entry.kind == Kind::Conflicted)
}

fn has_staged_changes(git: &Git, worktree: &Path) -> Result<bool, GitError> {
    let args = ["diff-index", "--cached", "--name-only", "-z", "HEAD"];
    git.read(worktree, &args).map(|names| !names.is_empty())
}

pub fn head(git: &Git, worktree: &Path) -> Result<String, GitError> {
    git.read_line(worktree, &["rev-parse", "HEAD"])
}

pub fn count_since(git: &Git, worktree: &Path, base: &str) -> Result<(usize, usize), GitError> {
    let since = format!("{base}..HEAD");
    let commits = git.read(worktree, &["rev-list", &since, "--"])?;
    let files = [
        "diff",
        "--no-renames",
        "--name-only",
        "-z",
        base,
        "HEAD",
        "--",
    ];
    let files = git.read(worktree, &files)?;
    let ends = |listed: &[u8], end: u8| listed.iter().filter(|byte| **byte == end).count();
    Ok((ends(&commits, b'\n'), ends(&files, 0)))
}

pub fn branch(git: &Git, worktree: &Path) -> Result<Option<String>, GitError> {
    let lines = git.read_lines(worktree, &["symbolic-ref", "--quiet", "HEAD"])?;
    Ok(lines
        .and_then(|lines| lines.into_iter().next())
        .and_then(|name| name.strip_prefix(BRANCHES).map(str::to_string)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_repo::{self, TestRepo, git_in};

    const TITLE: &str = "Retry failed uploads";

    fn commit(repo: &TestRepo) -> Result<String, GitError> {
        commit_all(&test_repo::git(), repo.path(), TITLE, Hooks::Off)
    }

    #[test]
    fn commits_new_changed_and_deleted_files_with_the_title() {
        let repo = TestRepo::with_your_name();
        repo.write("old.txt", "old\n");
        repo.commit("Second");
        repo.write("README.md", "# changed\n");
        repo.write("src/new.txt", "new\n");
        std::fs::remove_file(repo.path().join("old.txt")).unwrap();
        let head = commit(&repo).unwrap();
        assert_eq!(
            repo.git(&["log", "-1", "--format=%H %s"]),
            format!("{head} {TITLE}")
        );
        assert_eq!(repo.git(&["status", "--porcelain"]), "");
        assert_eq!(
            repo.git(&["show", "--format=", "--name-status", "HEAD"]),
            "M\tREADME.md\nD\told.txt\nA\tsrc/new.txt"
        );
    }

    #[test]
    fn counts_the_commits_and_the_files_since_the_base() {
        let repo = TestRepo::with_your_name();
        let base = repo.git(&["rev-parse", "HEAD"]);
        let count = || count_since(&test_repo::git(), repo.path(), &base).unwrap();
        assert_eq!(count(), (0, 0));
        repo.write("src/new.txt", "new\n");
        repo.write("with space.txt", "new\n");
        repo.commit("Second");
        repo.write("src/new.txt", "newer\n");
        repo.commit("Third");
        assert_eq!(count(), (2, 2));
    }

    #[test]
    fn a_clean_worktree_keeps_its_commit() {
        let repo = TestRepo::with_your_name();
        let before = repo.git(&["rev-parse", "HEAD"]);
        assert_eq!(commit(&repo).unwrap(), before);
    }

    #[test]
    fn a_submodule_with_only_its_own_changes_makes_no_commit() {
        let repo = TestRepo::with_your_name();
        repo.add_submodule(&TestRepo::with_a_commit(), "mod");
        let before = repo.git(&["rev-parse", "HEAD"]);
        repo.write("mod/README.md", "# changed\n");
        assert_eq!(commit(&repo).unwrap(), before);
    }

    #[test]
    fn a_submodule_outside_a_sparse_checkout_stays_in_the_repo() {
        let repo = TestRepo::with_your_name();
        repo.write("src/a.txt", "one\n");
        repo.add_submodule(&TestRepo::with_a_commit(), "libs/net");
        repo.git(&["sparse-checkout", "set", "--cone", "src"]);
        let folder = tempfile::tempdir().unwrap();
        let worktree = folder.path().join("worktree");
        repo.git(&["worktree", "add", "-q", worktree.to_str().unwrap()]);
        std::fs::write(worktree.join("src/a.txt"), "two\n").unwrap();
        commit_all(&test_repo::git(), &worktree, TITLE, Hooks::Off).unwrap();
        assert_eq!(
            git_in(&worktree, &["show", "--format=", "--name-status", "HEAD"]),
            "M\tsrc/a.txt"
        );
    }

    #[test]
    fn a_file_in_place_of_a_submodule_is_committed() {
        let repo = TestRepo::with_your_name();
        repo.add_submodule(&TestRepo::with_a_commit(), "mod");
        std::fs::remove_dir_all(repo.path().join("mod")).unwrap();
        repo.write("mod", "a file\n");
        commit(&repo).unwrap();
        assert_eq!(
            repo.git(&["show", "--format=", "--name-status", "HEAD"]),
            "T\tmod"
        );
    }

    #[test]
    fn a_conflict_stays_and_git_says_why() {
        let repo = TestRepo::with_a_conflict_in("README.md");
        let error = commit(&repo).unwrap_err();
        assert!(error.to_string().contains("unmerged"), "{error}");
        assert_eq!(
            repo.git(&["diff", "--name-only", "--diff-filter=U"]),
            "README.md"
        );
    }

    #[test]
    fn a_hook_runs_only_when_hooks_are_on() {
        let repo = TestRepo::with_your_name();
        repo.write_program(".git/hooks/pre-commit", "#!/bin/sh\necho no >&2\nexit 1\n");
        repo.write("README.md", "# changed\n");
        let refused = commit_all(&test_repo::git(), repo.path(), TITLE, Hooks::On);
        assert_eq!(refused.unwrap_err().to_string(), "no");
        assert!(commit(&repo).is_ok());
    }

    #[test]
    fn a_hook_in_the_config_doesnt_run_when_hooks_are_off() {
        let repo = TestRepo::with_your_name();
        repo.git(&["config", "hook.linter.command", "exit 1 #"]);
        repo.git(&["config", "hook.linter.event", "pre-commit"]);
        repo.write("README.md", "# changed\n");
        assert!(commit(&repo).is_ok());
    }

    #[test]
    fn names_the_branch_or_none() {
        let repo = TestRepo::with_a_commit();
        let git = test_repo::git();
        assert_eq!(branch(&git, repo.path()).unwrap().as_deref(), Some("main"));
        repo.git(&["switch", "-q", "--detach"]);
        assert_eq!(branch(&git, repo.path()).unwrap(), None);
    }
}
