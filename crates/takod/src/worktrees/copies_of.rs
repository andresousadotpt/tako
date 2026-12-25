use std::io;
use std::sync::Arc;

use super::target::{Target, target_in};
use crate::arms::first_write;
use crate::copies::{Copies, Save};
use crate::daemon::Daemon;
use crate::git::{Git, GitError};

pub fn copies_of(
    daemon: &Daemon,
    git: &Git,
    target: &Target,
) -> Result<Option<Arc<Copies>>, GitError> {
    if !target.is_plain() {
        return Ok(None);
    }
    let home = &daemon.config().home;
    let copies = daemon
        .copies()
        .of(git, home, &target.session, &target.worktree);
    match copies {
        Ok(copies) => Ok(Some(copies)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(GitError::Files(error)),
    }
}

pub async fn start_again_if_lost(daemon: &Daemon, git: &Git, target: &Target) -> Option<Target> {
    let copies = copies_of(daemon, git, target).ok()??;
    let base = target.base.clone();
    let saving = tokio::task::spawn_blocking(move || copies.save_if_lost(&base));
    let Save { commit, .. } = saving.await.ok()?.ok()??;
    first_write::start_again_from(daemon, &target.session, &target.worktree, &commit);
    target_in(
        &daemon.session_file(&target.session).ok()?,
        &target.worktree,
    )
}
