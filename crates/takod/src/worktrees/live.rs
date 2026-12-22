use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use tako_protocol::arm::ArmId;
use tako_protocol::method;
use tako_protocol::storage::RepoId;
use tako_protocol::types::SessionId;
use tako_protocol::worktree::{FailedRead, GitFailedData, Watching, Worktree};
use tokio::sync::{Mutex as ReadLock, Notify};

use super::reading::{self, Reading};
use super::snapshot::{Snapshot, milliseconds_now};
use crate::clients::ConnectionId;
use crate::daemon::Daemon;
use crate::git::GitError;
use crate::git::changes::Change;
use crate::sessions::file::SessionFile;
use crate::timestamp;
use crate::worktree_methods::git_failure_in;

const SHORTEST_SHOWN_FAILURE: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub worktree: PathBuf,
    pub session: SessionId,
    pub repo: RepoId,
    pub arms: Vec<ArmId>,
    pub branch: String,
    pub base: String,
}

struct GoodRead {
    snapshot: Snapshot,
    at: String,
}

impl GoodRead {
    fn after(before: Option<&GoodRead>, reading: Reading) -> GoodRead {
        let before = before.map(|good| &good.snapshot);
        GoodRead {
            snapshot: Snapshot::next(before, reading, milliseconds_now()),
            at: timestamp::now(),
        }
    }
}

struct Failing {
    since: Instant,
    read: FailedRead,
}

#[derive(Default)]
struct Known {
    good: Option<GoodRead>,
    failing: Option<Failing>,
    sent: Option<Worktree>,
}

impl Known {
    fn fail(&mut self, error: GitFailedData) {
        let (since, at) = match self.failing.take() {
            Some(failing) => (failing.since, failing.read.at),
            None => (Instant::now(), timestamp::now()),
        };
        self.failing = Some(Failing {
            since,
            read: FailedRead { at, error },
        });
    }

    fn shown_failure(&self) -> Option<FailedRead> {
        self.failing
            .as_ref()
            .filter(|failing| failing.since.elapsed() >= SHORTEST_SHOWN_FAILURE)
            .map(|failing| failing.read.clone())
    }

    fn is_news(&self, worktree: &Worktree) -> bool {
        let sent = self.sent.as_ref().map(|sent| Worktree {
            read_at: worktree.read_at.clone(),
            ..sent.clone()
        });
        sent.as_ref() != Some(worktree)
    }
}

pub struct LatestRead {
    pub worktree: Worktree,
    pub is_failing: bool,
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

    fn watching(&self, worktree: &Path) -> Watching {
        self.state()
            .watching
            .get(worktree)
            .copied()
            .unwrap_or_default()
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
    if !is_followed || known.lock().await.good.is_none() {
        read(daemon, target, None).await?;
    }
    let known = known.lock().await;
    Ok(known.good.as_ref().and_then(|GoodRead { snapshot, .. }| {
        let file = snapshot.reading.files.get(path)?;
        Some(FileInWorktree {
            change: file.change.clone(),
            revision: snapshot.file_revision(path),
            worktree_revision: snapshot.revision,
        })
    }))
}

pub async fn read(
    daemon: &Daemon,
    target: &Target,
    asking: Option<ConnectionId>,
) -> Result<LatestRead, GitError> {
    let live = daemon.worktrees();
    let known = live.known(&target.worktree);
    let mut known = known.lock().await;
    let git = daemon.git().await;
    let (worktree, base) = (target.worktree.clone(), target.base.clone());
    let reading = tokio::task::spawn_blocking(move || reading::read(&git, &worktree, &base))
        .await
        .unwrap_or_else(|error| Err(GitError::Io(error.into())));
    let good = match reading {
        Ok(reading) => {
            known.failing = None;
            GoodRead::after(known.good.as_ref(), reading)
        }
        Err(error) => {
            if known.failing.is_none() {
                tracing::warn!(%error, worktree = %target.worktree.display(), "can't read a worktree's changes");
            }
            known.fail(git_failure_in(daemon, &target.repo, &error));
            known.good.take().ok_or(error)?
        }
    };
    let watching = live.watching(&target.worktree);
    let worktree = worktree_of(target, &good, known.shown_failure(), watching);
    known.good = Some(good);
    if known.is_news(&worktree) {
        known.sent = Some(worktree.clone());
        let mut viewers = live.viewers_of(&target.session);
        viewers.retain(|viewer| Some(*viewer) != asking);
        daemon.notify_connections(&viewers, method::WORKTREE_CHANGED, &worktree);
    }
    Ok(LatestRead {
        worktree,
        is_failing: known.failing.is_some(),
    })
}

fn worktree_of(
    target: &Target,
    good: &GoodRead,
    failed: Option<FailedRead>,
    watching: Watching,
) -> Worktree {
    let snapshot = &good.snapshot;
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
        read_at: good.at.clone(),
        failed,
    }
}
