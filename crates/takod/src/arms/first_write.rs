use std::path::Path;

use tako_protocol::arm::ArmId;
use tako_protocol::types::SessionId;

use crate::copies::Save;
use crate::daemon::Daemon;
use crate::sessions::file::{FirstWrite, LastWrite};
use crate::timestamp;
use crate::worktrees::live::Target;

pub fn remember(daemon: &Daemon, session: &SessionId, arm: &ArmId, folder: &Path, commit: &str) {
    let is_known = daemon
        .session_file(session)
        .is_ok_and(|file| file.first_write_in(folder).is_some());
    if is_known {
        return;
    }
    let first = FirstWrite {
        folder: folder.to_path_buf(),
        arm: arm.clone(),
        commit: commit.to_string(),
        at: timestamp::now(),
        is_said: false,
        started_again: false,
        last_write: None,
        undone: None,
    };
    daemon.change_session(session, |file| file.first_writes.push(first));
    daemon.worktrees().plan_again();
}

pub fn arm_wrote(daemon: &Daemon, session: &SessionId, arm: &ArmId, folder: &Path, commit: &str) {
    let last_write = LastWrite {
        arm: arm.clone(),
        commit: commit.to_string(),
    };
    let is_known = daemon.session_file(session).is_ok_and(|file| {
        file.first_write_in(folder)
            .is_none_or(|first| first.last_write.as_ref() == Some(&last_write))
    });
    if is_known {
        return;
    }
    daemon.change_session(session, |file| {
        if let Some(first) = file.first_write_in_mut(folder) {
            first.last_write = Some(last_write);
        }
    });
}

pub fn start_again_after(daemon: &Daemon, session: &SessionId, folder: &Path, save: &Save) {
    if save.is_first {
        start_again_from(daemon, session, folder, &save.commit);
    }
}

pub fn start_again_from(daemon: &Daemon, session: &SessionId, folder: &Path, commit: &str) {
    let has_an_old_base = daemon.session_file(session).is_ok_and(|file| {
        file.first_write_in(folder)
            .is_some_and(|first| first.commit != commit)
    });
    if !has_an_old_base {
        return;
    }
    daemon.change_session(session, |file| {
        if let Some(first) = file.first_write_in_mut(folder) {
            first.commit = commit.to_string();
            first.at = timestamp::now();
            first.started_again = true;
            first.last_write = None;
            first.undone = None;
        }
    });
    daemon.worktrees().plan_again();
}

pub fn cant_redo(daemon: &Daemon, target: &Target) {
    let Some(after) = target.redo.as_ref().and_then(|redo| redo.after.clone()) else {
        return;
    };
    let is_the_same = |first: &FirstWrite| {
        let undone = first.undone.as_ref();
        undone.is_some_and(|undone| undone.after.as_ref() == Some(&after))
    };
    let is_known = daemon.session_file(&target.session).is_ok_and(|file| {
        file.first_write_in(&target.worktree)
            .is_some_and(is_the_same)
    });
    if !is_known {
        return;
    }
    daemon.change_session(&target.session, |file| {
        if let Some(first) = file.first_write_in_mut(&target.worktree)
            && is_the_same(first)
        {
            first.undone = None;
        }
    });
    daemon.worktrees().plan_again();
}
