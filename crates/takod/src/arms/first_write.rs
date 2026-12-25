use std::path::Path;

use tako_protocol::arm::ArmId;
use tako_protocol::types::SessionId;

use crate::copies::Save;
use crate::daemon::Daemon;
use crate::sessions::file::FirstWrite;
use crate::timestamp;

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
    };
    daemon.change_session(session, |file| file.first_writes.push(first));
    daemon.worktrees().plan_again();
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
        }
    });
    daemon.worktrees().plan_again();
}
