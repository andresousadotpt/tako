use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use tako_protocol::arm::ArmId;
use tako_protocol::worktree::Watching;
use tokio::sync::{Notify, watch as latest};
use tokio::task::JoinHandle;
use tokio::time::sleep;

use super::live::{Target, read, targets};
use super::watch;
use crate::daemon::Daemon;
use crate::watcher::CodeWatcher;

const READ_AGAIN_AFTER: Duration = Duration::from_secs(2);

async fn is_read(daemon: &Daemon, target: &Target) -> bool {
    let latest = read(daemon, target, None).await;
    latest.is_ok_and(|latest| latest.failure.is_none())
}

struct Follower {
    target: latest::Sender<Target>,
    changed: Arc<Notify>,
    task: JoinHandle<()>,
}

impl Follower {
    fn start(daemon: &Arc<Daemon>, target: Target) -> Follower {
        let (sender, receiver) = latest::channel(target);
        let changed = Arc::new(Notify::new());
        Follower {
            target: sender,
            task: tokio::spawn(follow(Arc::clone(daemon), receiver, Arc::clone(&changed))),
            changed,
        }
    }
}

impl Drop for Follower {
    fn drop(&mut self) {
        self.task.abort();
    }
}

pub fn start(daemon: &Arc<Daemon>) {
    tokio::spawn(keep_following(Arc::clone(daemon)));
}

async fn keep_following(daemon: Arc<Daemon>) {
    let mut followers: BTreeMap<PathBuf, Follower> = BTreeMap::new();
    loop {
        let wanted = wanted(&daemon);
        followers.retain(|worktree, _| wanted.contains_key(worktree));
        daemon
            .worktrees()
            .keep_watching(|worktree| wanted.contains_key(worktree));
        for (worktree, target) in wanted {
            let follower = followers
                .entry(worktree)
                .or_insert_with(|| Follower::start(&daemon, target.clone()));
            follower
                .target
                .send_if_modified(|current| replace_if_other(current, target));
        }
        for target in ended_turns(&daemon) {
            match followers.get(&target.worktree) {
                Some(follower) => follower.changed.notify_one(),
                None => read_later(&daemon, target),
            }
        }
        daemon.worktrees().next_plan().await;
    }
}

fn replace_if_other(current: &mut Target, target: Target) -> bool {
    let is_other = *current != target;
    if is_other {
        *current = target;
    }
    is_other
}

fn wanted(daemon: &Daemon) -> BTreeMap<PathBuf, Target> {
    let viewed = daemon
        .worktrees()
        .viewed_sessions()
        .into_iter()
        .filter_map(|session| daemon.session_file(&session).ok())
        .flat_map(|file| targets(&file));
    let in_turn = daemon
        .arms()
        .in_turn()
        .into_iter()
        .filter_map(|arm| target_of(daemon, &arm));
    viewed
        .chain(in_turn)
        .filter(|target| target.merged.is_none())
        .map(|target| (target.worktree.clone(), target))
        .collect()
}

fn target_of(daemon: &Daemon, arm: &ArmId) -> Option<Target> {
    let session = daemon.session_of(arm)?;
    let file = daemon.session_file(&session).ok()?;
    targets(&file)
        .into_iter()
        .find(|target| target.arms.contains(arm))
}

fn ended_turns(daemon: &Daemon) -> Vec<Target> {
    daemon
        .worktrees()
        .take_ended_turns()
        .iter()
        .filter_map(|arm| target_of(daemon, arm))
        .collect()
}

fn read_later(daemon: &Arc<Daemon>, target: Target) {
    let daemon = Arc::clone(daemon);
    tokio::spawn(async move { read(&daemon, &target, None).await.ok() });
}

async fn follow(daemon: Arc<Daemon>, mut target: latest::Receiver<Target>, changed: Arc<Notify>) {
    let worktree = target.borrow().worktree.clone();
    let watcher = start_watcher(&daemon, &worktree, &changed).await;
    let watching = if watcher.is_some() {
        Watching::Events
    } else {
        Watching::Polling
    };
    daemon.worktrees().set_watching(&worktree, watching);
    loop {
        let current = target.borrow_and_update().clone();
        let reads_again = !is_read(&daemon, &current).await || watching == Watching::Polling;
        tokio::select! {
            () = changed.notified() => {}
            () = sleep(READ_AGAIN_AFTER), if reads_again => {}
            is_open = target.changed() => if is_open.is_err() {
                return;
            }
        }
    }
}

async fn start_watcher(
    daemon: &Daemon,
    worktree: &Path,
    changed: &Arc<Notify>,
) -> Option<CodeWatcher> {
    let git = daemon.git().await;
    let (folder, changed) = (worktree.to_path_buf(), Arc::clone(changed));
    let started = tokio::task::spawn_blocking(move || watch::watch(git, &folder, changed)).await;
    match started {
        Ok(Ok(watcher)) => Some(watcher),
        Ok(Err(error)) => {
            tracing::warn!(%error, worktree = %worktree.display(), "can't watch a worktree, so takod polls it");
            None
        }
        Err(error) => {
            tracing::error!(%error, "the start of a watch failed");
            None
        }
    }
}
