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

use super::file_diff::NewSide;
use super::merged::{self, CommittedWork};
use super::reading;
use super::snapshot::{Snapshot, milliseconds_now};
use super::stories::{self, Stories};
use super::story_inputs::{self, Before, StoryInputs};
use crate::clients::ConnectionId;
use crate::daemon::Daemon;
use crate::git::changes::Change;
use crate::git::{Git, GitError};
use crate::sessions::file::{ArmRecord, SessionFile};
use crate::story;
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
    pub base_branch: Option<String>,
    pub merged: Option<CommittedWork>,
    pub pull_request: Option<PullRequestWork>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PullRequestWork {
    pub work: CommittedWork,
    pub title: String,
}

impl Target {
    pub fn text_folder(&self) -> &Path {
        self.committed()
            .map_or(&self.worktree, |committed| &committed.folder)
    }

    fn committed(&self) -> Option<&CommittedWork> {
        let of_a_pull_request = self.pull_request.as_ref().map(|theirs| &theirs.work);
        self.merged.as_ref().or(of_a_pull_request)
    }

    pub fn new_side(&self) -> NewSide<'_> {
        self.committed().map_or(NewSide::OnDisk, |committed| {
            NewSide::InCommit(&committed.commit)
        })
    }

    pub fn merged_story(&self, home: &Path) -> Option<PathBuf> {
        let arm = self.arms.first()?;
        Some(merged::story_path(home, &self.session, arm))
    }
}

struct GoodRead {
    snapshot: Snapshot,
    story: StoryInputs,
    at: String,
}

impl GoodRead {
    fn merged(
        git: &Git,
        target: &Target,
        work: &CommittedWork,
        before: Option<&GoodRead>,
        story: Option<&Path>,
    ) -> Result<GoodRead, GitError> {
        let reading = merged::read(git, &target.base, work)?;
        let snapshot_before = before.map(|good| &good.snapshot);
        Ok(GoodRead {
            snapshot: Snapshot::next(snapshot_before, reading, milliseconds_now()),
            story: story.map(merged::read_story).unwrap_or_default(),
            at: timestamp::now(),
        })
    }

    fn in_a_pull_request(
        git: &Git,
        target: &Target,
        theirs: &PullRequestWork,
        before: Option<&GoodRead>,
    ) -> Result<GoodRead, GitError> {
        let CommittedWork { folder, commit } = &theirs.work;
        let reading = merged::read(git, &target.base, &theirs.work)?;
        let inputs_before = before.map(GoodRead::as_before);
        let before_the_story = inputs_before.as_ref();
        let story = story_inputs::in_commits(
            git,
            folder,
            &target.base,
            commit,
            &reading,
            before_the_story,
        );
        let snapshot_before = before.map(|good| &good.snapshot);
        Ok(GoodRead {
            snapshot: Snapshot::next(snapshot_before, reading, milliseconds_now()),
            story,
            at: timestamp::now(),
        })
    }

    fn as_before(&self) -> Before<'_> {
        Before {
            reading: &self.snapshot.reading,
            inputs: &self.story,
        }
    }

    fn on_disk(
        git: &Git,
        target: &Target,
        before: Option<&GoodRead>,
        known_values: &[String],
    ) -> Result<GoodRead, GitError> {
        let reading = reading::read(git, &target.worktree, &target.base)?;
        let inputs_before = before.map(GoodRead::as_before);
        let story = story_inputs::read(
            git,
            &target.worktree,
            &target.base,
            &reading,
            inputs_before.as_ref(),
            known_values,
        );
        let snapshot_before = before.map(|good| &good.snapshot);
        Ok(GoodRead {
            snapshot: Snapshot::next(snapshot_before, reading, milliseconds_now()),
            story,
            at: timestamp::now(),
        })
    }
}

struct Failing {
    since: Instant,
    read: FailedRead,
}

#[derive(Default)]
struct Known {
    good: Option<Arc<GoodRead>>,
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
    pub failure: Option<GitFailedData>,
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
    opened: Notify,
    stories: Stories,
}

impl LiveWorktrees {
    pub fn view(&self, connection: ConnectionId, session: &SessionId) {
        let before = self.state().viewers.insert(connection, session.clone());
        if before.as_ref() != Some(session) {
            self.opened.notify_one();
        }
        self.plan_again();
    }

    pub fn stop_viewing(&self, connection: ConnectionId) {
        if self.state().viewers.remove(&connection).is_some() {
            self.plan_again();
        }
    }

    pub fn stop_every_view_of(&self, session: &SessionId) {
        self.state().viewers.retain(|_, viewed| viewed != session);
        self.stories.forget_session(session);
        self.plan_again();
    }

    pub fn forget(&self, worktree: &Path) {
        self.state().known.remove(worktree);
        self.stories.forget_worktree(worktree);
    }

    pub fn turn_ended(&self, arm: &ArmId) {
        self.state().ended_turns.push(arm.clone());
        self.plan_again();
    }

    pub fn plan_again(&self) {
        self.plan_changed.notify_one();
    }

    pub fn stories(&self) -> &Stories {
        &self.stories
    }

    pub fn viewers_of(&self, session: &SessionId) -> Vec<ConnectionId> {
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

    pub async fn next_opened(&self) {
        self.opened.notified().await;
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
        let Some(worktree) = record.worktree() else {
            continue;
        };
        let shared = targets
            .iter_mut()
            .find(|target| target.worktree == worktree.worktree);
        match shared {
            Some(target) => target.arms.push(record.arm.clone()),
            None => targets.push(Target {
                worktree: worktree.worktree.clone(),
                session: file.session.clone(),
                repo: record.repo.clone(),
                arms: vec![record.arm.clone()],
                branch: worktree.branch.clone(),
                base: worktree.base.clone(),
                base_branch: worktree.base_branch.clone(),
                merged: merged_work(file, record),
                pull_request: None,
            }),
        }
    }
    targets
}

pub fn everything_shown(file: &SessionFile) -> Vec<Target> {
    let mut targets = targets(file);
    targets.extend(pull_request(file));
    targets
}

pub fn pull_request(file: &SessionFile) -> Option<Target> {
    let theirs = file.pull_request.as_ref()?;
    let place = theirs.place.as_ref()?;
    let read = theirs.done()?;
    let shown = &theirs.commits.as_ref()?.shown;
    Some(Target {
        worktree: read.worktree.clone(),
        session: file.session.clone(),
        repo: place.repo.clone(),
        arms: Vec::new(),
        branch: read.branch.clone(),
        base: shown.base.clone(),
        base_branch: Some(read.base.clone()),
        merged: None,
        pull_request: Some(PullRequestWork {
            work: CommittedWork {
                folder: place.folder.clone(),
                commit: shown.head.clone(),
            },
            title: read.title.clone(),
        }),
    })
}

fn merged_work(file: &SessionFile, record: &ArmRecord) -> Option<CommittedWork> {
    Some(CommittedWork {
        commit: record.merged_at.clone()?,
        folder: file.folder_of(&record.repo)?.to_path_buf(),
    })
}

pub fn target_of_worktree(daemon: &Daemon, worktree: &Path) -> Option<Target> {
    everything_shown(&daemon.session_with_worktree(worktree)?)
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
    read_if_not_followed(daemon, target).await?;
    let known = daemon.worktrees().known(&target.worktree);
    let known = known.lock().await;
    Ok(known.good.as_deref().and_then(|GoodRead { snapshot, .. }| {
        let file = snapshot.reading.files.get(path)?;
        Some(FileInWorktree {
            change: file.change.clone(),
            revision: snapshot.file_revision(path),
            worktree_revision: snapshot.revision,
        })
    }))
}

pub async fn files_digest(daemon: &Daemon, worktree: &Path) -> Option<String> {
    let known = daemon.worktrees().known(worktree);
    let known = known.lock().await;
    Some(known.good.as_deref()?.snapshot.reading.files_digest())
}

pub async fn story_inputs(daemon: &Daemon, target: &Target) -> Result<StoryInputs, GitError> {
    read(daemon, target, None).await?;
    let known = daemon.worktrees().known(&target.worktree);
    let known = known.lock().await;
    let good = known.good.as_deref();
    Ok(good.map(|good| good.story.clone()).unwrap_or_default())
}

pub async fn read_if_not_followed(daemon: &Daemon, target: &Target) -> Result<(), GitError> {
    let live = daemon.worktrees();
    let is_followed = live.state().watching.contains_key(&target.worktree);
    if !is_followed || !live.stories.has(&target.worktree) {
        read(daemon, target, None).await?;
    }
    Ok(())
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
    let (reads, before) = (target.clone(), known.good.clone());
    let known_values = daemon.secret_values();
    let story = target.merged_story(&daemon.config().home);
    let good = tokio::task::spawn_blocking(move || {
        let before = before.as_deref();
        match (&reads.merged, &reads.pull_request) {
            (Some(work), _) => GoodRead::merged(&git, &reads, work, before, story.as_deref()),
            (None, Some(theirs)) => GoodRead::in_a_pull_request(&git, &reads, theirs, before),
            (None, None) => GoodRead::on_disk(&git, &reads, before, &known_values),
        }
    })
    .await
    .unwrap_or_else(|error| Err(GitError::Io(error.into())));
    let good = match good {
        Ok(good) => {
            known.failing = None;
            Arc::new(good)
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
    let is_story_news = live.stories.keep(change_of(target, &worktree, &good.story));
    known.good = Some(good);
    if known.is_news(&worktree) {
        known.sent = Some(worktree.clone());
        let mut viewers = live.viewers_of(&target.session);
        viewers.retain(|viewer| Some(*viewer) != asking);
        daemon.notify_connections(&viewers, method::WORKTREE_CHANGED, &worktree);
    }
    if is_story_news {
        stories::tell_viewers(daemon, &target.session);
    }
    Ok(LatestRead {
        worktree,
        failure: known
            .failing
            .as_ref()
            .map(|failing| failing.read.error.clone()),
    })
}

fn change_of(target: &Target, worktree: &Worktree, inputs: &StoryInputs) -> story::Change {
    let pull_request = target.pull_request.as_ref();
    story::Change {
        repo: worktree.repo.clone(),
        worktree: worktree.worktree.clone(),
        files: worktree.files.clone(),
        generated: inputs.generated.clone(),
        users: inputs.names.users.clone(),
        story_file: inputs.story_file.clone(),
        title: pull_request.map(|theirs| theirs.title.clone()),
    }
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
        watching: match (&target.merged, &target.pull_request) {
            (Some(_), _) => Watching::Merged,
            (None, Some(_)) => Watching::PullRequest,
            (None, None) if reading.is_gone => Watching::Gone,
            (None, None) => watching,
        },
        read_at: good.at.clone(),
        failed,
    }
}
