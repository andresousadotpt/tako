use std::path::Path;

use super::{Git, GitError, fields};

const BRANCHES: &str = "refs/heads/";

pub fn known(git: &Git, folder: &Path, remote: &str) -> Result<Option<String>, GitError> {
    let head = tracked(remote, "HEAD");
    let lines = git.read_lines(folder, &["symbolic-ref", "--quiet", &head])?;
    Ok(lines
        .and_then(|lines| lines.into_iter().next())
        .and_then(|name| name.strip_prefix(&tracked(remote, "")).map(str::to_string)))
}

pub fn ask(git: &Git, folder: &Path, remote: &str) -> Result<String, GitError> {
    let args = ["ls-remote", "--symref", "--", remote, "HEAD"];
    let printed = git.read_line(folder, &args)?;
    printed
        .lines()
        .find_map(|line| line.strip_prefix("ref: ")?.split('\t').next())
        .and_then(|name| name.strip_prefix(BRANCHES))
        .map(str::to_string)
        .ok_or_else(|| fields::unreadable(&args))
}

pub fn commits_it_lacks(
    git: &Git,
    folder: &Path,
    commit: &str,
    remote: &str,
    branch: &str,
) -> Result<Option<u32>, GitError> {
    let not_there = format!("^{}", tracked(remote, branch));
    let args = ["rev-list", "--count", commit, &not_there, "--"];
    let lines = git.read_lines(folder, &args)?;
    Ok(lines.and_then(|lines| lines.first()?.parse().ok()))
}

fn tracked(remote: &str, branch: &str) -> String {
    format!("refs/remotes/{remote}/{branch}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_repo::{self, TestRepo};

    fn with_remote(remote: &TestRepo) -> TestRepo {
        let repo = TestRepo::with_a_commit();
        repo.git(&["remote", "add", "origin", &remote.path().to_string_lossy()]);
        repo
    }

    #[test]
    fn a_clone_knows_the_default_branch() {
        let repo = with_remote(&TestRepo::bare());
        let git = test_repo::git();
        assert_eq!(known(&git, repo.path(), "origin").unwrap(), None);
        let head = "refs/remotes/origin/HEAD";
        repo.git(&["symbolic-ref", head, "refs/remotes/origin/release/2"]);
        let branch = known(&git, repo.path(), "origin").unwrap();
        assert_eq!(branch.as_deref(), Some("release/2"));
    }

    #[test]
    fn asks_the_remote_for_its_default_branch() {
        let git = test_repo::git();
        let empty = TestRepo::bare();
        assert!(ask(&git, with_remote(&empty).path(), "origin").is_err());
        let remote = TestRepo::with_a_commit();
        remote.git(&["branch", "-m", "trunk"]);
        let repo = with_remote(&remote);
        assert_eq!(ask(&git, repo.path(), "origin").unwrap(), "trunk");
    }

    #[test]
    fn counts_the_commits_the_default_branch_lacks() {
        let repo = TestRepo::with_a_commit();
        let git = test_repo::git();
        let count = || commits_it_lacks(&git, repo.path(), "HEAD", "origin", "main").unwrap();
        assert_eq!(count(), None);
        repo.git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
        assert_eq!(count(), Some(0));
        repo.write("mine.txt", "mine\n");
        repo.commit("Mine");
        assert_eq!(count(), Some(1));
    }
}
