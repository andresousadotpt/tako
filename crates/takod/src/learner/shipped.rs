use std::sync::Arc;

use tako_protocol::arm::ArmId;
use tako_protocol::storage::RepoId;
use tako_protocol::types::SessionId;
use tako_protocol::worktree::FileStatus;

use super::events::{Event, ShippedBy, What};
use crate::daemon::Daemon;
use crate::git::changes::Change;

pub fn shipped(
    daemon: &Arc<Daemon>,
    session: &SessionId,
    (repo, arm): (&RepoId, Option<&ArmId>),
    changes: &[Change],
    by: ShippedBy,
) {
    if daemon.is_a_bots(session) {
        return;
    }
    let has_text_to_know = |change: &&Change| {
        change.status != FileStatus::Deleted && change.submodule_commit.is_none()
    };
    let changes: Vec<&Change> = changes.iter().filter(has_text_to_know).collect();
    let files: Vec<String> = changes.iter().map(|change| change.path.clone()).collect();
    if files.is_empty() {
        return;
    }
    let lines = changes
        .iter()
        .fold(0_u32, |lines, change| lines.saturating_add(change.added));
    let task = daemon.task(session).map(|task| task.task);
    let run = daemon.runs().get(session);
    let run = run.filter(|run| Some(&run.task) == task.as_ref());
    let shown_name = |arm: &ArmId| {
        let in_the_loop = run.as_ref().and_then(|run| run.shown_name_of(arm));
        in_the_loop.unwrap_or(&arm.0).to_string()
    };
    let what = What::Shipped {
        lines,
        by,
        learning_off: run.as_ref().is_some_and(|run| run.learning.just_ships()),
        arm: arm.map(shown_name),
    };
    let event = Event::now(what).about(files).in_task(session, task);
    if let Err(error) = super::record(daemon, Some(repo), event) {
        tracing::warn!(%error, "can't save which files shipped");
    }
}
