use std::collections::BTreeMap;
use std::io;
use std::sync::Arc;
use std::time::Duration;

use notify_debouncer_full::notify;
use tako_protocol::arm::ArmId;
use tako_protocol::worktree::Watching;
use tokio::sync::watch as latest;
use tokio::task::JoinHandle;
use tokio::time::sleep;

use super::copies_of::copies_of;
use super::live::{read, read_in};
use super::pending::Pending;
use super::target::{ShownFolder, Target, worktrees_and_plain_folders};
use super::watch;
use crate::copies::scope::Scope;
use crate::daemon::Daemon;
use crate::git::GitError;
use crate::watcher::CodeWatcher;

const READ_AGAIN_AFTER: Duration = Duration::from_secs(2);
const LONGEST_WAIT: Duration = Duration::from_secs(60);

async fn is_read(daemon: &Daemon, target: &Target, scope: Scope) -> bool {
    let latest = read_in(daemon, target, scope, None).await;
    latest.is_ok_and(|latest| latest.failure.is_none())
}

struct Follower {
    target: latest::Sender<Target>,
    pending: Arc<Pending>,
    task: JoinHandle<()>,
}

impl Follower {
    fn start(daemon: &Arc<Daemon>, target: Target) -> Follower {
        let (sender, receiver) = latest::channel(target);
        let pending = Arc::new(Pending::default());
        Follower {
            target: sender,
            task: tokio::spawn(follow(Arc::clone(daemon), receiver, Arc::clone(&pending))),
            pending,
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
    let mut followers: BTreeMap<ShownFolder, Follower> = BTreeMap::new();
    loop {
        let wanted = wanted(&daemon);
        followers.retain(|shown, _| wanted.contains_key(shown));
        daemon
            .worktrees()
            .keep_watching(|shown| wanted.contains_key(shown));
        for (shown, target) in wanted {
            let follower = followers
                .entry(shown)
                .or_insert_with(|| Follower::start(&daemon, target.clone()));
            follower
                .target
                .send_if_modified(|current| replace_if_other(current, target));
        }
        for target in ended_turns(&daemon) {
            match followers.get(&target.shown()) {
                Some(follower) => follower.pending.add(Scope::Everything),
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

fn wanted(daemon: &Daemon) -> BTreeMap<ShownFolder, Target> {
    let viewed = daemon
        .worktrees()
        .viewed_sessions()
        .into_iter()
        .filter_map(|session| daemon.session_file(&session).ok())
        .flat_map(|file| worktrees_and_plain_folders(&file));
    let in_turn = daemon
        .arms()
        .in_turn()
        .into_iter()
        .filter_map(|arm| target_of(daemon, &arm));
    viewed
        .chain(in_turn)
        .filter(|target| target.merged.is_none())
        .map(|target| (target.shown(), target))
        .collect()
}

fn target_of(daemon: &Daemon, arm: &ArmId) -> Option<Target> {
    let session = daemon.session_of(arm)?;
    let file = daemon.session_file(&session).ok()?;
    worktrees_and_plain_folders(&file)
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

async fn follow(daemon: Arc<Daemon>, mut target: latest::Receiver<Target>, pending: Arc<Pending>) {
    let first = target.borrow().clone();
    let watcher = start_watcher(&daemon, &first, &pending).await;
    let watching = if watcher.is_some() {
        Watching::Events
    } else {
        Watching::Polling
    };
    daemon.worktrees().set_watching(first.shown(), watching);
    let mut scope = Scope::Everything;
    let mut failures = 0;
    loop {
        let current = target.borrow_and_update().clone();
        if scope == Scope::Everything {
            pending.take();
        }
        let is_read = is_read(&daemon, &current, scope).await;
        failures = if is_read { 0 } else { failures + 1 };
        let waits_for_the_next_try = !is_read && current.is_plain();
        let next_try = if waits_for_the_next_try {
            next_try_after(failures)
        } else {
            READ_AGAIN_AFTER
        };
        scope = tokio::select! {
            () = pending.next(), if !waits_for_the_next_try => match pending.take() {
                Some(scope) if is_read => scope,
                _ => Scope::Everything,
            },
            () = sleep(next_try), if !is_read || watching == Watching::Polling => Scope::Everything,
            is_open = target.changed() => match is_open {
                Ok(()) => Scope::Everything,
                Err(_) => return,
            }
        };
    }
}

fn next_try_after(failures: u32) -> Duration {
    let doubled = 2_u32.saturating_pow(failures.saturating_sub(1));
    READ_AGAIN_AFTER.saturating_mul(doubled).min(LONGEST_WAIT)
}

async fn start_watcher(
    daemon: &Daemon,
    target: &Target,
    pending: &Arc<Pending>,
) -> Option<CodeWatcher> {
    match watch(daemon, target, Arc::clone(pending)).await {
        Ok(watcher) => Some(watcher),
        Err(error) => {
            tracing::warn!(%error, worktree = %target.worktree.display(), "can't watch a folder, so takod polls it");
            None
        }
    }
}

async fn watch(
    daemon: &Daemon,
    target: &Target,
    pending: Arc<Pending>,
) -> Result<CodeWatcher, GitError> {
    let git = daemon.git().await;
    let copies = copies_of(daemon, &git, target)?;
    let (folder, is_plain) = (target.worktree.clone(), target.is_plain());
    let started = tokio::task::spawn_blocking(move || match copies {
        Some(copies) => watch::plain_folder(copies.git().clone(), &folder, pending),
        None if is_plain => Err(notify::Error::path_not_found().add_path(folder)),
        None => watch::worktree(git, &folder, pending),
    });
    let started = started
        .await
        .map_err(|error| GitError::Files(error.into()))?;
    started.map_err(|error| GitError::Files(io::Error::other(error)))
}
