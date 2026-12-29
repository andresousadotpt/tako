mod rows;
mod says;
mod seen;
pub mod turn_lines;

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use serde_json::Value;
use tako_protocol::activity::{ActivityChanged, ActivityRow, EndedTurn, HowItEnded};
use tako_protocol::arm::ArmId;
use tako_protocol::method;
use tako_protocol::storage::RepoId;
use tako_protocol::types::SessionId;

use crate::daemon::Daemon;
use crate::loops::runner::last_message;
use crate::sessions::file::SessionFile;
use rows::{Began, Send};
use seen::Seen;
use turn_lines::TurnLines;

pub use rows::Activity;

pub struct ArmInTurn<'a> {
    pub session: &'a SessionId,
    pub arm: &'a ArmId,
    pub repo: &'a RepoId,
}

pub fn turn_began(daemon: &Daemon, turn: &ArmInTurn<'_>) {
    let run = daemon.runs().get(turn.session);
    let in_the_loop = run.as_ref().and_then(|run| run.arm(turn.arm));
    let shown_name = run.as_ref().and_then(|run| run.shown_name_of(turn.arm));
    let began = Began {
        session: turn.session.clone(),
        arm: turn.arm.clone(),
        arm_file: in_the_loop.map(|arm| arm.name.clone()),
        name: shown_name.map_or_else(|| turn.arm.0.clone(), str::to_string),
        repo: turn.repo.clone(),
    };
    let row = daemon.activity().began(began, Instant::now());
    send(daemon, turn.session, row);
}

pub fn arm_did(daemon: &Arc<Daemon>, session: &SessionId, arm: &ArmId, update: &Value) {
    match daemon.activity().saw(arm, update, Instant::now()) {
        Send::Nothing => {}
        Send::Now(row) => send(daemon, session, *row),
        Send::After(wait) => {
            let (daemon, session, arm) = (Arc::clone(daemon), session.clone(), arm.clone());
            tokio::spawn(async move {
                tokio::time::sleep(wait).await;
                if let Some(row) = daemon.activity().newest_of(&arm, Instant::now()) {
                    send(&daemon, &session, row);
                }
            });
        }
    }
}

pub fn turn_ended(daemon: &Daemon, turn: &ArmInTurn<'_>, how: HowItEnded, lines: &TurnLines) {
    let is_in_a_loop = daemon.runs().session_of(turn.arm).is_some();
    let says = is_in_a_loop.then(|| {
        let history = daemon.arms().history(turn.arm).unwrap_or_default();
        says::first_sentence_of_the_summary(&last_message(&history))
    });
    end(daemon, turn.arm, how, lines, says.flatten());
}

pub fn turn_failed(daemon: &Daemon, arm: &ArmId, message: &str) {
    let says = Some(says::cut(message));
    let no_lines = TurnLines::default();
    end(daemon, arm, HowItEnded::Failed, &no_lines, says);
}

fn end(daemon: &Daemon, arm: &ArmId, how: HowItEnded, lines: &TurnLines, says: Option<String>) {
    let known_values = daemon.secret_values();
    let ended = |session: &SessionId, seen: &Seen| {
        let read = seen.files_read();
        let turn = EndedTurn {
            how,
            files_read: u32::try_from(read.len()).unwrap_or(u32::MAX),
            changed: lines.shown(&known_values),
            says,
        };
        let file = daemon.session_file(session).ok();
        (turn, file.map(|file| repos_of(&file, &read, lines)))
    };
    let Some((session, row)) = daemon.activity().ended(arm, ended) else {
        return;
    };
    send(daemon, &session, row);
}

fn repos_of(file: &SessionFile, read: &BTreeSet<&Path>, lines: &TurnLines) -> Vec<RepoId> {
    let worktrees = file.arms.iter().filter_map(|arm| arm.worktree_folder());
    let yours = file.repos.iter().map(|entry| entry.folder.as_path());
    let folders: BTreeSet<&Path> = worktrees.chain(yours).collect();
    let folder_of = |path: &&Path| {
        let around = folders.iter().filter(|folder| path.starts_with(folder));
        around.max_by_key(|folder| folder.components().count())
    };
    let with_reads: BTreeSet<_> = read.iter().filter_map(folder_of).collect();
    let mut repos = lines.repos().to_vec();
    repos.extend(
        with_reads
            .into_iter()
            .filter_map(|folder| file.repo_in(folder).cloned()),
    );
    let mut seen = BTreeSet::new();
    repos.retain(|repo| seen.insert(repo.clone()));
    repos
}

fn send(daemon: &Daemon, session: &SessionId, row: ActivityRow) {
    let changed = ActivityChanged {
        session: session.clone(),
        row,
    };
    daemon.notify_apps(method::ACTIVITY_CHANGED, changed);
}
