pub mod file_diff;
pub mod follow;
mod handoffs;
pub mod live;
pub mod loss;
pub mod place;
mod reading;
mod record;
pub mod remove;
pub mod snapshot;
pub mod stories;
mod story_inputs;
#[cfg(test)]
mod test_worktree;
mod watch;

use std::fs::DirBuilder;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tako_protocol::arm::ArmId;
use tako_protocol::storage::RepoId;
use tako_protocol::types::SessionId;

use crate::git::{CHECKOUT_LIMIT, Git, GitError};
use crate::layout::FOLDER_MODE;

pub const WORKTREES: &str = "worktrees";
pub const BRANCH_PREFIX: &str = "tako";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Worktree {
    pub worktree: PathBuf,
    pub branch: String,
    pub base: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewWorktree {
    pub folder: PathBuf,
    pub worktree: PathBuf,
    pub branch: String,
}

impl NewWorktree {
    pub fn for_arm(
        home: &Path,
        folder: &Path,
        repo: &RepoId,
        session: &SessionId,
        arm: &ArmId,
    ) -> NewWorktree {
        NewWorktree {
            folder: folder.to_path_buf(),
            worktree: home
                .join(WORKTREES)
                .join(&repo.0)
                .join(&session.0)
                .join(&arm.0),
            branch: format!("{BRANCH_PREFIX}/{session}/{arm}"),
        }
    }
}

pub fn create(git: &Git, new: &NewWorktree) -> Result<Worktree, GitError> {
    let base = git.read_line(&new.folder, &["rev-parse", "HEAD"])?;
    make_parent(&new.worktree)?;
    let path = new.worktree.to_string_lossy();
    let add = ["worktree", "add", "--lock", "-b", &new.branch, &path, &base];
    git.write(&new.folder, &add, CHECKOUT_LIMIT)?;
    keep_handoffs_out_of_git(&new.worktree);
    Ok(Worktree {
        worktree: new.worktree.clone(),
        branch: new.branch.clone(),
        base,
    })
}

fn keep_handoffs_out_of_git(worktree: &Path) {
    if let Err(error) = handoffs::keep_out_of_git(worktree) {
        tracing::warn!(worktree = %worktree.display(), %error, "can't keep handoff files out of git");
    }
}

fn make_parent(worktree: &Path) -> Result<(), GitError> {
    let Some(parent) = worktree.parent() else {
        return Ok(());
    };
    DirBuilder::new()
        .recursive(true)
        .mode(FOLDER_MODE)
        .create(parent)
        .map_err(GitError::Files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_repo::{self, TestRepo, git_in};

    fn new_worktree(home: &Path, folder: &Path) -> NewWorktree {
        NewWorktree::for_arm(
            home,
            folder,
            &RepoId("local/abc".to_string()),
            &SessionId("api".to_string()),
            &ArmId("fake-1".to_string()),
        )
    }

    #[test]
    fn names_the_folder_and_branch_from_the_repo_session_and_arm() {
        let new = new_worktree(Path::new("/home/.tako"), Path::new("/repos/api"));
        assert_eq!(
            new.worktree,
            Path::new("/home/.tako/worktrees/local/abc/api/fake-1")
        );
        assert_eq!(new.branch, "tako/api/fake-1");
    }

    #[test]
    fn creates_a_locked_worktree_on_a_new_branch_at_head() {
        let home = tempfile::tempdir().unwrap();
        let repo = TestRepo::with_a_commit();
        let new = new_worktree(home.path(), repo.path());
        let worktree = create(&test_repo::git(), &new).unwrap();
        assert_eq!(worktree.base, repo.git(&["rev-parse", "HEAD"]));
        assert!(worktree.worktree.join("README.md").is_file());
        assert_eq!(
            git_in(&worktree.worktree, &["branch", "--show-current"]),
            "tako/api/fake-1"
        );
        let listed = repo.git(&["worktree", "list", "--porcelain"]);
        assert!(listed.contains("locked"), "{listed}");
    }

    #[test]
    fn a_folder_with_no_commit_fails_with_gits_message() {
        let home = tempfile::tempdir().unwrap();
        let folder = tempfile::tempdir().unwrap();
        let new = new_worktree(home.path(), folder.path());
        let error = create(&test_repo::git(), &new).unwrap_err();
        assert!(matches!(error, GitError::Failed { ref output, .. } if !output.is_empty()));
    }
}
