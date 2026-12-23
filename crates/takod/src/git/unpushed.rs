use std::path::Path;

use super::changes::{index_env, index_with};
use super::patch::{self, AddedLines};
use super::status::{self, Kind};
use super::{CHECKOUT_LIMIT, Extra, Git, GitError, lfs};

const PATCH: [&str; 11] = [
    "--patch",
    "--unified=0",
    "--find-renames",
    "--text",
    "--no-color",
    "--no-ext-diff",
    "--no-textconv",
    "--submodule=short",
    "--ignore-submodules=none",
    "--src-prefix=a/",
    "--dst-prefix=b/",
];
const PLAIN_PATHS: [&str; 2] = ["-c", "core.quotePath=false"];
const OF_EACH_COMMIT: [&str; 5] = ["diff-tree", "--stdin", "-r", "--root", "--cc"];

pub fn commits(git: &Git, worktree: &Path, head: &str) -> Result<Vec<String>, GitError> {
    not_on(git, worktree, head, &["--remotes"])
}

pub fn commits_after(
    git: &Git,
    worktree: &Path,
    head: &str,
    pushed: &str,
) -> Result<Vec<String>, GitError> {
    if is_known(git, worktree, pushed)? {
        not_on(git, worktree, head, &["--remotes", pushed])
    } else {
        commits(git, worktree, head)
    }
}

pub fn commits_after_a_merge(
    git: &Git,
    worktree: &Path,
    head: &str,
    merged: &str,
    branch: &str,
) -> Result<Option<Vec<String>>, GitError> {
    if !is_known(git, worktree, merged)? {
        return Ok(None);
    }
    let its_own_branch = format!("--exclude=*/{branch}");
    let on = [its_own_branch.as_str(), "--remotes", merged];
    not_on(git, worktree, head, &on).map(Some)
}

fn is_known(git: &Git, worktree: &Path, commit: &str) -> Result<bool, GitError> {
    let object = format!("{commit}^{{commit}}");
    let found = git.read_lines(worktree, &["cat-file", "-e", &object])?;
    Ok(found.is_some())
}

fn not_on(git: &Git, worktree: &Path, head: &str, on: &[&str]) -> Result<Vec<String>, GitError> {
    let args = [&["rev-list", head, "--not"], on, &["--"]].concat();
    let extra = Extra {
        limit: Some(CHECKOUT_LIMIT),
        ..Extra::default()
    };
    let printed = git.read_with(worktree, &args, extra)?;
    Ok(super::non_empty_lines(&super::text(&printed)))
}

pub fn lines_in_commits(
    git: &Git,
    worktree: &Path,
    commits: &[String],
) -> Result<Vec<AddedLines>, GitError> {
    if commits.is_empty() {
        return Ok(Vec::new());
    }
    let args = [&PLAIN_PATHS[..], &OF_EACH_COMMIT, &PATCH].concat();
    of_commits(git, worktree, commits, &args).map(|printed| patch::added_lines(&printed))
}

pub fn has_lfs_files(git: &Git, worktree: &Path, commits: &[String]) -> Result<bool, GitError> {
    if commits.is_empty() || !lfs::is_set_up(git, worktree)? {
        return Ok(false);
    }
    let names = ["--name-only", "--no-commit-id", "-z"];
    let args = [&OF_EACH_COMMIT[..], &names].concat();
    lfs::tracks_any(git, worktree, of_commits(git, worktree, commits, &args)?)
}

fn of_commits(
    git: &Git,
    worktree: &Path,
    commits: &[String],
    args: &[&str],
) -> Result<Vec<u8>, GitError> {
    let extra = Extra {
        input: Some(format!("{}\n", commits.join("\n")).into_bytes()),
        limit: Some(CHECKOUT_LIMIT),
        ..Extra::default()
    };
    git.read_with(worktree, args, extra)
}

pub fn lines_not_committed(git: &Git, worktree: &Path) -> Result<Vec<AddedLines>, GitError> {
    let entries = status::read(git, worktree)?.entries;
    if entries.is_empty() {
        return Ok(Vec::new());
    }
    let new_files: Vec<&str> = entries
        .iter()
        .filter(|entry| entry.kind == Kind::Untracked && !entry.path.ends_with('/'))
        .map(|entry| entry.path.as_str())
        .collect();
    let index = index_with(git, worktree, &new_files)?;
    let args = [&PLAIN_PATHS[..], &["diff"], &PATCH, &["HEAD", "--"]].concat();
    let extra = Extra {
        env: &index_env(index.path()),
        limit: Some(CHECKOUT_LIMIT),
        ..Extra::default()
    };
    let printed = git.read_with(worktree, &args, extra)?;
    Ok(patch::added_lines(&printed))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_repo::{self, TestRepo};

    fn places(lines: &[AddedLines]) -> Vec<(&str, u32, &str)> {
        lines
            .iter()
            .map(|added| (added.path.as_str(), added.first_line, added.text.as_str()))
            .collect()
    }

    fn pushed_repo() -> TestRepo {
        let repo = TestRepo::with_a_commit();
        repo.git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
        repo
    }

    fn in_commits(repo: &TestRepo) -> Vec<AddedLines> {
        let git = test_repo::git();
        let commits = commits(&git, repo.path(), "HEAD").unwrap();
        lines_in_commits(&git, repo.path(), &commits).unwrap()
    }

    #[test]
    fn a_line_a_later_commit_removes_still_counts() {
        let repo = pushed_repo();
        assert!(in_commits(&repo).is_empty());
        repo.write("é key.txt", "first\n");
        let first = repo.commit("Add");
        std::fs::remove_file(repo.path().join("é key.txt")).unwrap();
        repo.commit("Remove");
        let found = in_commits(&repo);
        assert_eq!(places(&found), [("é key.txt", 1, "first\n")]);
        assert_eq!(found[0].commit.as_deref(), Some(first.as_str()));
    }

    #[test]
    fn a_repo_that_was_never_pushed_gives_its_first_commit() {
        let repo = TestRepo::with_a_commit();
        assert_eq!(places(&in_commits(&repo)), [("README.md", 1, "# api\n")]);
    }

    #[test]
    fn a_commit_tako_pushed_isnt_new_even_when_no_remote_branch_has_it() {
        let repo = pushed_repo();
        let git = test_repo::git();
        let after = |pushed: &str| commits_after(&git, repo.path(), "HEAD", pushed).unwrap();
        repo.write("one.txt", "one\n");
        let first = repo.commit("One");
        assert_eq!(after(&first), Vec::<String>::new());
        repo.write("two.txt", "two\n");
        let second = repo.commit("Two");
        assert_eq!(after(&first), std::slice::from_ref(&second));
        let gone = "0123456789012345678901234567890123456789";
        assert_eq!(after(gone), [second, first]);
    }

    #[test]
    fn work_after_a_merge_counts_even_when_its_own_branch_has_it() {
        let repo = pushed_repo();
        let git = test_repo::git();
        let after = |merged: &str| {
            commits_after_a_merge(&git, repo.path(), "HEAD", merged, "tako/retry").unwrap()
        };
        repo.write("one.txt", "one\n");
        let merged = repo.commit("One");
        assert_eq!(after(&merged), Some(Vec::new()));
        repo.write("two.txt", "two\n");
        let later = repo.commit("Two");
        repo.git(&["update-ref", "refs/remotes/origin/tako/retry", "HEAD"]);
        assert_eq!(after(&merged), Some(vec![later]));
        repo.git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
        assert_eq!(after(&merged), Some(Vec::new()));
        assert_eq!(after("0123456789012345678901234567890123456789"), None);
    }

    #[test]
    fn a_change_that_isnt_committed_gives_new_and_changed_lines() {
        let repo = pushed_repo();
        let git = test_repo::git();
        assert!(lines_not_committed(&git, repo.path()).unwrap().is_empty());
        repo.write("README.md", "# api\nmore\n");
        repo.write("src/new.txt", "new\n");
        repo.write("src/raw.bin", b"\0raw\n");
        repo.write(".gitattributes", "*.txt -diff\n");
        let status = repo.git(&["status", "--porcelain"]);
        let found = lines_not_committed(&git, repo.path()).unwrap();
        assert_eq!(
            places(&found),
            [
                (".gitattributes", 1, "*.txt -diff\n"),
                ("README.md", 2, "more\n"),
                ("src/new.txt", 1, "new\n"),
                ("src/raw.bin", 1, "\0raw\n"),
            ]
        );
        assert_eq!(repo.git(&["status", "--porcelain"]), status);
    }

    #[test]
    fn your_diff_settings_change_nothing() {
        let repo = pushed_repo();
        for (name, value) in [
            ("diff.noprefix", "true"),
            ("color.ui", "always"),
            ("diff.external", "/no/such/program"),
            ("diff.interHunkContext", "9"),
        ] {
            repo.git(&["config", name, value]);
        }
        repo.write("README.md", "# api\nmore\n");
        let found = lines_not_committed(&test_repo::git(), repo.path()).unwrap();
        assert_eq!(places(&found), [("README.md", 2, "more\n")]);
        repo.commit("More");
        assert_eq!(places(&in_commits(&repo)), [("README.md", 2, "more\n")]);
    }

    #[test]
    fn finds_lfs_files_only_when_lfs_is_set_up() {
        let repo = pushed_repo();
        repo.write("README.md", "# changed\n");
        repo.commit("Second");
        let git = test_repo::git();
        let has = || {
            let commits = commits(&git, repo.path(), "HEAD").unwrap();
            has_lfs_files(&git, repo.path(), &commits).unwrap()
        };
        repo.write(".gitattributes", "*.psd filter=lfs\n");
        repo.write("logo.psd", "pointer\n");
        repo.commit("Logo");
        assert!(!has());
        repo.git(&["config", "filter.lfs.clean", "cat"]);
        assert!(has());
        repo.git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
        assert!(!has());
    }
}
