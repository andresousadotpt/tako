use std::fs::DirBuilder;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tako_protocol::arm::ArmId;
use tako_protocol::storage::RepoId;
use tako_protocol::types::SessionId;

use crate::git::{Git, GitError};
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

pub fn create(git: &Path, new: &NewWorktree) -> Result<Worktree, GitError> {
    let folder = Git {
        program: git,
        folder: &new.folder,
    };
    let base = folder.run(&["rev-parse", "HEAD"])?;
    make_parent(&new.worktree)?;
    let path = new.worktree.to_string_lossy();
    folder.run(&["worktree", "add", "-b", &new.branch, &path, &base])?;
    folder.run(&["worktree", "lock", &path])?;
    Ok(Worktree {
        worktree: new.worktree.clone(),
        branch: new.branch.clone(),
        base,
    })
}

fn make_parent(worktree: &Path) -> Result<(), GitError> {
    let Some(parent) = worktree.parent() else {
        return Ok(());
    };
    DirBuilder::new()
        .recursive(true)
        .mode(FOLDER_MODE)
        .create(parent)
        .map_err(GitError::Run)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::process::Command;

    use super::*;

    const GIT: &str = "/usr/bin/git";

    fn git(folder: &Path, args: &[&str]) -> String {
        Git {
            program: Path::new(GIT),
            folder,
        }
        .run(args)
        .unwrap()
    }

    fn repo_with_a_commit(folder: &Path) {
        let status = Command::new(GIT)
            .arg("-C")
            .arg(folder)
            .args(["init", "-q", "-b", "main"])
            .status()
            .unwrap();
        assert!(status.success());
        fs::write(folder.join("README.md"), "# api\n").unwrap();
        git(folder, &["add", "README.md"]);
        git(
            folder,
            &[
                "-c",
                "user.name=tako",
                "-c",
                "user.email=tako@example.com",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "-q",
                "-m",
                "First",
            ],
        );
    }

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
        let folder = tempfile::tempdir().unwrap();
        repo_with_a_commit(folder.path());
        let new = new_worktree(home.path(), folder.path());
        let worktree = create(Path::new(GIT), &new).unwrap();
        assert_eq!(worktree.base, git(folder.path(), &["rev-parse", "HEAD"]));
        assert!(worktree.worktree.join("README.md").is_file());
        assert_eq!(
            git(&worktree.worktree, &["branch", "--show-current"]),
            "tako/api/fake-1"
        );
        let listed = git(folder.path(), &["worktree", "list", "--porcelain"]);
        assert!(listed.contains("locked"), "{listed}");
    }

    #[test]
    fn a_folder_with_no_commit_fails_with_gits_message() {
        let home = tempfile::tempdir().unwrap();
        let folder = tempfile::tempdir().unwrap();
        let new = new_worktree(home.path(), folder.path());
        let error = create(Path::new(GIT), &new).unwrap_err();
        assert!(matches!(error, GitError::Failed(ref message) if !message.is_empty()));
    }
}
