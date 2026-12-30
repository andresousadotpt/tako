use std::path::Path;

use serde::{Deserialize, Serialize};

use super::{Git, GitError};

const NOT_AN_ANCESTOR: i32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BaseBranch {
    pub branch: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote: Option<String>,
}

impl BaseBranch {
    pub fn commit_with(
        &self,
        git: &Git,
        folder: &Path,
        commit: &str,
    ) -> Result<Option<String>, GitError> {
        for reference in self.references() {
            if let Some(newest) = commit_at(git, folder, &reference)?
                && is_ancestor(git, folder, commit, &newest)?
            {
                return Ok(Some(newest));
            }
        }
        Ok(None)
    }

    fn references(&self) -> impl Iterator<Item = String> {
        let branch = &self.branch;
        let on_the_remote = self.remote.as_ref();
        on_the_remote
            .map(|remote| format!("refs/remotes/{remote}/{branch}"))
            .into_iter()
            .chain([format!("refs/heads/{branch}")])
    }
}

fn commit_at(git: &Git, folder: &Path, reference: &str) -> Result<Option<String>, GitError> {
    let commit = format!("{reference}^{{commit}}");
    let args = ["rev-parse", "--verify", "--quiet", &commit];
    let lines = git.with_no_network().read_lines(folder, &args)?;
    Ok(lines.and_then(|lines| lines.into_iter().next()))
}

pub fn is_ancestor(git: &Git, folder: &Path, commit: &str, of: &str) -> Result<bool, GitError> {
    let args = ["merge-base", "--is-ancestor", commit, of];
    match git.with_no_network().read(folder, &args) {
        Ok(_) => Ok(true),
        Err(GitError::Failed {
            exit: Some(NOT_AN_ANCESTOR),
            ..
        }) => Ok(false),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_repo::{self, TestRepo};

    fn main_of(remote: Option<&str>) -> BaseBranch {
        BaseBranch {
            branch: "main".to_string(),
            remote: remote.map(str::to_string),
        }
    }

    fn with_a_commit_on_a_branch() -> (TestRepo, String) {
        let repo = TestRepo::with_your_name();
        repo.git(&["switch", "-q", "-c", "work"]);
        repo.write("mine.txt", "mine\n");
        repo.commit("Mine");
        let commit = repo.git(&["rev-parse", "HEAD"]);
        repo.git(&["switch", "-q", "main"]);
        (repo, commit)
    }

    fn found(repo: &TestRepo, base: &BaseBranch, commit: &str) -> Option<String> {
        let git = test_repo::git();
        base.commit_with(&git, repo.path(), commit).unwrap()
    }

    #[test]
    fn a_merge_on_your_mac_counts() {
        let (repo, commit) = with_a_commit_on_a_branch();
        assert_eq!(found(&repo, &main_of(None), &commit), None);
        repo.git(&["merge", "-q", "--no-ff", "-m", "Merge", "work"]);
        let merged = Some(repo.git(&["rev-parse", "main"]));
        assert_eq!(found(&repo, &main_of(None), &commit), merged);
        assert_eq!(found(&repo, &main_of(Some("origin")), &commit), merged);
    }

    #[test]
    fn a_merge_your_repo_knows_from_the_remote_counts_first() {
        let (repo, commit) = with_a_commit_on_a_branch();
        repo.git(&["update-ref", "refs/remotes/origin/main", "work"]);
        assert_eq!(found(&repo, &main_of(None), &commit), None);
        let on_the_remote = Some(commit.clone());
        let of_origin = main_of(Some("origin"));
        assert_eq!(found(&repo, &of_origin, &commit), on_the_remote);
        repo.git(&["merge", "-q", "--no-ff", "-m", "Merge", "work"]);
        assert_eq!(found(&repo, &of_origin, &commit), on_the_remote);
    }

    #[test]
    fn a_squash_merge_isnt_found() {
        let (repo, commit) = with_a_commit_on_a_branch();
        repo.git(&["merge", "-q", "--squash", "work"]);
        repo.commit("Squashed");
        assert_eq!(found(&repo, &main_of(None), &commit), None);
    }

    #[test]
    fn a_base_branch_thats_gone_has_nothing() {
        let (repo, commit) = with_a_commit_on_a_branch();
        let gone = BaseBranch {
            branch: "trunk".to_string(),
            remote: Some("origin".to_string()),
        };
        assert_eq!(found(&repo, &gone, &commit), None);
    }

    #[test]
    fn a_commit_git_doesnt_know_is_an_error() {
        let repo = TestRepo::with_a_commit();
        let unknown = "0123456789012345678901234567890123456789";
        let git = test_repo::git();
        let asked = main_of(None).commit_with(&git, repo.path(), unknown);
        assert!(asked.is_err());
    }
}
