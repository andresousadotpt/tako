use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tako_protocol::arm::ArmId;
use tako_protocol::method;
use tako_protocol::session::UncommittedWorktree;
use tako_protocol::storage::RepoId;
use tako_protocol::types::SessionId;
use tako_protocol::worktree::{Watching, Worktree};
use tokio::sync::{Mutex as ReadLock, Notify};

use super::reading::{self, MAX_FILES};
use super::snapshot::{Snapshot, milliseconds_now};
use crate::clients::ConnectionId;
use crate::daemon::Daemon;
use crate::git::GitError;
use crate::git::changes::Change;
use crate::sessions::file::SessionFile;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub worktree: PathBuf,
    pub session: SessionId,
    pub repo: RepoId,
    pub arms: Vec<ArmId>,
    pub branch: String,
    pub base: String,
}

#[derive(Default)]
struct Known {
    snapshot: Option<Snapshot>,
    sent: Option<Worktree>,
}

#[derive(Default)]
struct State {
    viewers: BTreeMap<ConnectionId, SessionId>,
    known: HashMap<PathBuf, Arc<ReadLock<Known>>>,
    watching: HashMap<PathBuf, Watching>,
    ended_turns: Vec<ArmId>,
}

#[derive(Default)]
pub struct LiveWorktrees {
    state: Mutex<State>,
    plan_changed: Notify,
}

impl LiveWorktrees {
    pub fn view(&self, connection: ConnectionId, session: &SessionId) {
        self.state().viewers.insert(connection, session.clone());
        self.plan_again();
    }

    pub fn stop_viewing(&self, connection: ConnectionId) {
        if self.state().viewers.remove(&connection).is_some() {
            self.plan_again();
        }
    }

    pub fn stop_every_view_of(&self, session: &SessionId) {
        self.state().viewers.retain(|_, viewed| viewed != session);
        self.plan_again();
    }

    pub fn forget(&self, worktree: &Path) {
        self.state().known.remove(worktree);
    }

    pub fn turn_ended(&self, arm: &ArmId) {
        self.state().ended_turns.push(arm.clone());
        self.plan_again();
    }

    pub fn plan_again(&self) {
        self.plan_changed.notify_one();
    }

    fn viewers_of(&self, session: &SessionId) -> Vec<ConnectionId> {
        self.state()
            .viewers
            .iter()
            .filter(|(_, viewed)| *viewed == session)
            .map(|(connection, _)| *connection)
            .collect()
    }

    pub fn viewed_sessions(&self) -> Vec<SessionId> {
        self.state().viewers.values().cloned().collect()
    }

    pub fn take_ended_turns(&self) -> Vec<ArmId> {
        std::mem::take(&mut self.state().ended_turns)
    }

    pub async fn next_plan(&self) {
        self.plan_changed.notified().await;
    }

    pub fn set_watching(&self, worktree: &Path, watching: Watching) {
        self.state()
            .watching
            .insert(worktree.to_path_buf(), watching);
    }

    pub fn keep_watching(&self, is_followed: impl Fn(&Path) -> bool) {
        self.state()
            .watching
            .retain(|worktree, _| is_followed(worktree));
    }

    fn known(&self, worktree: &Path) -> Arc<ReadLock<Known>> {
        let mut state = self.state();
        Arc::clone(state.known.entry(worktree.to_path_buf()).or_default())
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub fn targets(file: &SessionFile) -> Vec<Target> {
    let mut targets: Vec<Target> = Vec::new();
    for record in &file.arms {
        let shared = targets
            .iter_mut()
            .find(|target| target.worktree == record.worktree);
        match shared {
            Some(target) => target.arms.push(record.arm.clone()),
            None => targets.push(Target {
                worktree: record.worktree.clone(),
                session: file.session.clone(),
                repo: record.repo.clone(),
                arms: vec![record.arm.clone()],
                branch: record.branch.clone(),
                base: record.base.clone(),
            }),
        }
    }
    targets
}

pub fn target_of_worktree(daemon: &Daemon, worktree: &Path) -> Option<Target> {
    targets(&daemon.session_with_worktree(worktree)?)
        .into_iter()
        .find(|target| target.worktree == worktree)
}

pub struct FileInWorktree {
    pub change: Change,
    pub revision: u64,
    pub worktree_revision: u64,
}

pub async fn changed_file(
    daemon: &Daemon,
    target: &Target,
    path: &str,
) -> Result<Option<FileInWorktree>, GitError> {
    let live = daemon.worktrees();
    let known = live.known(&target.worktree);
    let is_followed = live.state().watching.contains_key(&target.worktree);
    if !is_followed || known.lock().await.snapshot.is_none() {
        read(daemon, target, None).await?;
    }
    let known = known.lock().await;
    Ok(known.snapshot.as_ref().and_then(|snapshot| {
        let file = snapshot.reading.files.get(path)?;
        Some(FileInWorktree {
            change: file.change.clone(),
            revision: snapshot.file_revision(path),
            worktree_revision: snapshot.revision,
        })
    }))
}

pub async fn uncommitted(
    daemon: &Daemon,
    target: &Target,
) -> Result<Option<UncommittedWorktree>, GitError> {
    read(daemon, target, None).await?;
    let known = daemon.worktrees().known(&target.worktree);
    let known = known.lock().await;
    Ok(known.snapshot.as_ref().and_then(|snapshot| {
        let files = &snapshot.reading.uncommitted;
        let more = files.len().saturating_sub(MAX_FILES);
        (!files.is_empty()).then(|| UncommittedWorktree {
            worktree: target.worktree.clone(),
            revision: snapshot.revision,
            files: files.keys().take(MAX_FILES).cloned().collect(),
            more_files: u32::try_from(more).unwrap_or(u32::MAX),
        })
    }))
}

pub async fn read(
    daemon: &Daemon,
    target: &Target,
    asking: Option<ConnectionId>,
) -> Result<Worktree, GitError> {
    let live = daemon.worktrees();
    let known = live.known(&target.worktree);
    let mut known = known.lock().await;
    let git = daemon.git().await;
    let (worktree, base) = (target.worktree.clone(), target.base.clone());
    let reading = tokio::task::spawn_blocking(move || reading::read(&git, &worktree, &base))
        .await
        .map_err(|error| GitError::Io(error.into()))??;
    let snapshot = Snapshot::next(known.snapshot.as_ref(), reading, milliseconds_now());
    let watching = live.state().watching.get(&target.worktree).copied();
    let read = worktree_of(target, &snapshot, watching.unwrap_or_default());
    known.snapshot = Some(snapshot);
    if known.sent.as_ref() != Some(&read) {
        known.sent = Some(read.clone());
        let mut viewers = live.viewers_of(&target.session);
        viewers.retain(|viewer| Some(*viewer) != asking);
        daemon.notify_connections(&viewers, method::WORKTREE_CHANGED, &read);
    }
    Ok(read)
}

fn worktree_of(target: &Target, snapshot: &Snapshot, watching: Watching) -> Worktree {
    let reading = &snapshot.reading;
    Worktree {
        worktree: target.worktree.clone(),
        session: target.session.clone(),
        repo: target.repo.clone(),
        arms: target.arms.clone(),
        branch: target.branch.clone(),
        base: target.base.clone(),
        head: if reading.head.is_empty() {
            target.base.clone()
        } else {
            reading.head.clone()
        },
        files: snapshot.files(),
        more_files: snapshot.more_files(),
        revision: snapshot.revision,
        watching: if reading.is_gone {
            Watching::Gone
        } else {
            watching
        },
    }
}
