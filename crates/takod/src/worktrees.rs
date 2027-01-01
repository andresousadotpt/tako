mod copies_of;
pub mod file_diff;
pub mod follow;
pub mod handoffs;
pub mod live;
pub mod loss;
pub mod merged;
mod pending;
pub mod place;
mod plain_folder;
pub mod reading;
pub mod record;
pub mod remove;
pub mod snapshot;
pub mod stories;
mod story_inputs;
mod story_names;
pub mod target;
#[cfg(test)]
pub mod test_worktree;
mod watch;

use std::fs::DirBuilder;
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tako_protocol::arm::ArmId;
use tako_protocol::storage::RepoId;
use tako_protocol::types::SessionId;

pub use self::copies_of::copies_of;
use self::place::is_missing;
use crate::bots::record::BotRecord;
use crate::git::hooks::Hooks;
use crate::git::{CHECKOUT_LIMIT, Git, GitError, LOCAL_LIMIT, commit};
use crate::layout::FOLDER_MODE;
use crate::repo_settings;

pub const WORKTREES: &str = "worktrees";
pub const MAX_FILES: usize = 5_000;
pub const BRANCH_PREFIX: &str = "tako";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Worktree {
    pub worktree: PathBuf,
    pub branch: String,
    pub base: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_branch: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewWorktree {
    pub folder: PathBuf,
    pub worktree: PathBuf,
    pub branch: String,
    pub base: Option<String>,
    pub base_branch: Option<String>,
    pub hooks: Hooks,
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
            base: None,
            base_branch: None,
            hooks: hooks_of(home, repo),
        }
    }

    pub fn on_the_branch_of(self, bot: Option<&BotRecord>) -> NewWorktree {
        match bot {
            Some(bot) => NewWorktree {
                branch: bot.branch(),
                base: bot.starts_at.as_ref().map(|head| head.commit.clone()),
                base_branch: bot.starts_at.as_ref().map(|head| head.branch.clone()),
                ..self
            },
            None => self,
        }
    }
}

fn hooks_of(home: &Path, repo: &RepoId) -> Hooks {
    repo_settings::read_git(home, repo).map_or(Hooks::Off, |settings| settings.git_hooks())
}

pub fn create(git: &Git, new: &NewWorktree) -> Result<Worktree, GitError> {
    let base = match &new.base {
        Some(base) => base.clone(),
        None => git.read_line(&new.folder, &["rev-parse", "HEAD"])?,
    };
    let base_branch = match &new.base_branch {
        Some(branch) => Some(branch.clone()),
        None => commit::branch(git, &new.folder)?,
    };
    make_parent(&new.worktree)?;
    let leftovers = Leftovers::of(git, new, &base)?;
    let path = new.worktree.to_string_lossy();
    let add = ["worktree", "add", "--lock", "-b", &new.branch, &path, &base];
    git.with_hooks(new.hooks, &new.folder)
        .and_then(|git| git.write(&new.folder, &add, CHECKOUT_LIMIT))
        .and_then(|()| record::keep(git, &new.folder, &new.worktree))
        .inspect_err(|_| warn_if_kept(leftovers.remove(git)))?;
    keep_handoffs_out_of_git(&new.worktree);
    Ok(Worktree {
        worktree: new.worktree.clone(),
        branch: new.branch.clone(),
        base,
        base_branch,
    })
}

pub fn next_branch(git: &Git, folder: &Path, first: &str) -> Result<String, GitError> {
    let list = ["for-each-ref", "--format=%(refname)"];
    let taken = git.read_lines(folder, &list)?.unwrap_or_default();
    let is_taken = |branch: &str| {
        let (itself, merged) = (format!("/{branch}"), format!("/{branch}/{}", merged::LAST));
        let mut names = taken.iter();
        names.any(|name| name.ends_with(&itself) || name.ends_with(&merged))
    };
    let mut branches = (2_u32..).map(|number| format!("{first}-{number}"));
    Ok(branches
        .find(|branch| !is_taken(branch))
        .unwrap_or_else(|| first.to_string()))
}

fn keep_handoffs_out_of_git(worktree: &Path) {
    if let Err(error) = handoffs::keep_out_of_git(worktree) {
        tracing::warn!(worktree = %worktree.display(), %error, "can't keep handoff files out of git");
    }
}

struct Leftovers<'a> {
    new: &'a NewWorktree,
    base: &'a str,
    branch: String,
    may_remove_the_folder: bool,
    may_remove_the_branch: bool,
}

impl Leftovers<'_> {
    fn of<'a>(git: &Git, new: &'a NewWorktree, base: &'a str) -> Result<Leftovers<'a>, GitError> {
        let branch = format!("refs/heads/{}", new.branch);
        let find_branch = ["rev-parse", "--verify", "--quiet", &branch];
        let has_branch = git.read_lines(&new.folder, &find_branch)?.is_some();
        Ok(Leftovers {
            new,
            base,
            branch,
            may_remove_the_folder: is_missing(&new.worktree),
            may_remove_the_branch: !has_branch,
        })
    }

    fn remove(&self, git: &Git) -> Result<(), GitError> {
        let folder = &self.new.folder;
        let git = git.with_hooks(Hooks::Off, folder)?;
        if self.may_remove_the_folder && !is_missing(&self.new.worktree) {
            let path = self.new.worktree.to_string_lossy();
            let remove = ["worktree", "remove", "--force", "--force", &path];
            warn_if_kept(git.write(folder, &remove, CHECKOUT_LIMIT));
        }
        let is_in_use = self.may_remove_the_folder && !is_missing(&self.new.worktree);
        if self.may_remove_the_branch && !is_in_use {
            let delete = ["update-ref", "-d", &self.branch, self.base];
            warn_if_kept(git.write(folder, &delete, LOCAL_LIMIT));
        }
        Ok(())
    }
}

fn warn_if_kept(removed: Result<(), GitError>) {
    if let Err(error) = removed {
        tracing::warn!(%error, "can't remove what a failed worktree left");
    }
}

fn make_parent(worktree: &Path) -> Result<(), GitError> {
    worktree.parent().map_or(Ok(()), make_folder)
}

pub fn make_folder(folder: &Path) -> Result<(), GitError> {
    DirBuilder::new()
        .recursive(true)
        .mode(FOLDER_MODE)
        .create(folder)
        .map_err(|error| GitError::Files(cant_create(folder, &error)))
}

fn cant_create(folder: &Path, error: &io::Error) -> io::Error {
    let message = format!("Can't create {}: {error}", folder.display());
    io::Error::new(error.kind(), message)
}

#[cfg(test)]
mod tests {
    use std::fs::{self, Permissions};
    use std::os::unix::fs::PermissionsExt;

    use super::*;
    use crate::git::hooks::Hooks;
    use crate::git::test_repo::{self, TestRepo, git_in};

    fn new_worktree(home: &Path, folder: &Path) -> NewWorktree {
        new_worktree_of("local/abc", home, folder)
    }

    fn new_worktree_of(repo: &str, home: &Path, folder: &Path) -> NewWorktree {
        NewWorktree::for_arm(
            home,
            folder,
            &RepoId(repo.to_string()),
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
        assert_eq!(worktree.base_branch.as_deref(), Some("main"));
        assert!(worktree.worktree.join("README.md").is_file());
        assert_eq!(
            git_in(&worktree.worktree, &["branch", "--show-current"]),
            "tako/api/fake-1"
        );
        let listed = repo.git(&["worktree", "list", "--porcelain"]);
        assert!(listed.contains("locked"), "{listed}");
    }

    #[test]
    fn a_commit_lands_in_its_own_repo_when_two_repos_have_a_worktree_with_one_name() {
        let home = tempfile::tempdir().unwrap();
        let git = test_repo::git().with_worktrees_in(home.path());
        let make = |id: &str| {
            let repo = TestRepo::with_your_name();
            let new = new_worktree_of(id, home.path(), repo.path());
            (create(&git, &new).unwrap(), repo)
        };
        let made = ["github.com/acme/api", "github.com/acme/web"].map(make);
        for (worktree, repo) in &made {
            fs::write(worktree.worktree.join("client.rs"), "one\n").unwrap();
            let head = commit::commit_all(&git, &worktree.worktree, "Retry", Hooks::Off).unwrap();
            assert_eq!(repo.git(&["rev-parse", &worktree.branch]), head);
            let count = ["rev-list", "--count", &worktree.branch];
            assert_eq!(repo.git(&count), "2");
        }
    }

    #[test]
    fn the_next_branch_is_the_first_name_nothing_has() {
        const FIRST: &str = "tako/api/fake-1";
        let repo = TestRepo::with_a_commit();
        let next = || next_branch(&test_repo::git(), repo.path(), FIRST).unwrap();
        let add = |reference: &str| repo.git(&["update-ref", reference, "HEAD"]);
        assert_eq!(next(), "tako/api/fake-1-2");
        add("refs/heads/tako/api/fake-1-2");
        assert_eq!(next(), "tako/api/fake-1-3");
        add("refs/remotes/origin/tako/api/fake-1-3");
        assert_eq!(next(), "tako/api/fake-1-4");
        add("refs/tako/merged/tako/api/fake-1-4/last");
        assert_eq!(next(), "tako/api/fake-1-5");
        add("refs/heads/tako/api/fake-1-50");
        assert_eq!(next(), "tako/api/fake-1-5");
    }

    fn fail_the_checkout(repo: &TestRepo) {
        let hook = repo.path().join(".git/hooks/post-checkout");
        fs::create_dir_all(hook.parent().unwrap()).unwrap();
        fs::write(&hook, "#!/bin/sh\nexit 1\n").unwrap();
        fs::set_permissions(&hook, Permissions::from_mode(0o755)).unwrap();
    }

    #[test]
    fn a_failed_worktree_leaves_no_folder_and_no_branch() {
        let home = tempfile::tempdir().unwrap();
        let repo = TestRepo::with_a_commit();
        fail_the_checkout(&repo);
        let new = NewWorktree {
            hooks: Hooks::On,
            ..new_worktree(home.path(), repo.path())
        };
        create(&test_repo::git(), &new).unwrap_err();
        assert!(!new.worktree.exists());
        assert_eq!(repo.git(&["branch", "--list", &new.branch]), "");
        assert_eq!(repo.git(&["worktree", "list"]).lines().count(), 1);
    }

    #[test]
    fn a_failed_worktree_keeps_a_branch_that_was_there() {
        let home = tempfile::tempdir().unwrap();
        let repo = TestRepo::with_a_commit();
        let new = new_worktree(home.path(), repo.path());
        repo.git(&["branch", &new.branch]);
        create(&test_repo::git(), &new).unwrap_err();
        assert!(
            repo.git(&["branch", "--list", &new.branch])
                .contains(&new.branch)
        );
    }

    #[test]
    fn a_failed_worktree_keeps_a_folder_that_was_there() {
        let home = tempfile::tempdir().unwrap();
        let repo = TestRepo::with_a_commit();
        let new = new_worktree(home.path(), repo.path());
        let notes = new.worktree.join("notes.txt");
        fs::create_dir_all(&new.worktree).unwrap();
        fs::write(&notes, "yours").unwrap();
        create(&test_repo::git(), &new).unwrap_err();
        assert_eq!(fs::read_to_string(&notes).unwrap(), "yours");
        assert_eq!(repo.git(&["branch", "--list", &new.branch]), "");
    }

    #[test]
    fn a_worktrees_folder_tako_cant_create_is_named_in_the_error() {
        let home = tempfile::tempdir().unwrap();
        let repo = TestRepo::with_a_commit();
        fs::write(home.path().join(WORKTREES), "").unwrap();
        let new = new_worktree(home.path(), repo.path());
        let error = create(&test_repo::git(), &new).unwrap_err().to_string();
        let folder = new.worktree.parent().unwrap().display().to_string();
        assert!(
            error.starts_with(&format!("Can't create {folder}: ")),
            "{error}"
        );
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
