use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use tako_protocol::arm::ArmId;
use tako_protocol::method;
use tako_protocol::types::SessionId;
use tako_protocol::worktree::{FailedRead, GitFailedData, LeftOut, Watching, Worktree};
use tokio::sync::{Mutex as ReadLock, Notify};

use super::copies_of::{copies_of, start_again_if_lost};
use super::merged::{self, CommittedWork};
use super::reading::Reading;
use super::snapshot::{Snapshot, milliseconds_now};
use super::stories::{self, Stories};
use super::story_inputs::{self, Before, StoryInputs};
use super::target::{PullRequestWork, ShownFolder};
pub use super::target::{
    Target, everything_shown, pull_request, target_in, target_of_worktree, targets,
};
use super::{plain_folder, reading};
use crate::arms::first_write;
use crate::clients::ConnectionId;
use crate::copies::scope::Scope;
use crate::copies::{self, Copies};
use crate::daemon::Daemon;
use crate::first_commit::repo_now::RepoNow;
use crate::git::changes::Change;
use crate::git::{Git, GitError};
use crate::scratch;
use crate::story;
use crate::timestamp;
use crate::worktree_methods::git_failure_in;

const MAX_LEFT_OUT: usize = 100;
const SHORTEST_SHOWN_FAILURE: Duration = Duration::from_secs(2);

struct GoodRead {
    base: String,
    snapshot: Snapshot,
    story: StoryInputs,
    can_redo: bool,
    can_be_a_repo: bool,
    at: String,
}

impl GoodRead {
    fn next(
        target: &Target,
        before: Option<&GoodRead>,
        reading: Reading,
        story: StoryInputs,
    ) -> GoodRead {
        let before = before.map(|good| &good.snapshot);
        GoodRead {
            base: target.base.clone(),
            snapshot: Snapshot::next(before, reading, milliseconds_now()),
            story,
            can_redo: false,
            can_be_a_repo: false,
            at: timestamp::now(),
        }
    }

    fn in_your_folder(
        git: &Git,
        copies: Option<&Copies>,
        target: &Target,
        scope: Scope,
        before: Option<&GoodRead>,
    ) -> Result<GoodRead, GitError> {
        let Some(copies) = copies else {
            let story = StoryInputs::default();
            return Ok(GoodRead::next(target, before, Reading::gone(), story));
        };
        let from_the_same_base = before.filter(|good| good.can_go_on_from(target));
        let reading_before = from_the_same_base.map(|good| &good.snapshot.reading);
        let (folder, base) = (&target.worktree, &target.base);
        let read = plain_folder::read(copies, folder, base, scope, reading_before)?;
        let inputs_before = from_the_same_base.map(GoodRead::as_before);
        let story = story_inputs::with_no_story_file(
            &read.look.git,
            folder,
            base,
            &read.reading,
            inputs_before.as_ref(),
        );
        let can_redo = target.redo.as_ref().is_some_and(|redo| {
            let after = redo.after.as_deref();
            after.is_none_or(|after| read.is_as_in(folder, after))
        });
        let next = GoodRead::next(target, from_the_same_base, read.reading, story);
        Ok(GoodRead {
            can_redo,
            can_be_a_repo: can_be_a_repo(git, folder),
            ..next
        })
    }

    fn can_go_on_from(&self, target: &Target) -> bool {
        self.base == target.base && !self.snapshot.reading.is_gone
    }

    fn merged(
        git: &Git,
        target: &Target,
        work: &CommittedWork,
        before: Option<&GoodRead>,
        story: Option<&Path>,
    ) -> Result<GoodRead, GitError> {
        let reading = merged::read(git, &target.base, work)?;
        let story = story.map(merged::read_story).unwrap_or_default();
        Ok(GoodRead::next(target, before, reading, story))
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
        Ok(GoodRead::next(target, before, reading, story))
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
        Ok(GoodRead::next(target, before, reading, story))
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
    known: HashMap<ShownFolder, Arc<ReadLock<Known>>>,
    watching: HashMap<ShownFolder, Watching>,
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

    pub fn forget(&self, shown: &ShownFolder) {
        self.state().known.remove(shown);
        self.stories.forget_folder(shown);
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

    pub fn set_watching(&self, shown: ShownFolder, watching: Watching) {
        self.state().watching.insert(shown, watching);
    }

    fn watching(&self, shown: &ShownFolder) -> Watching {
        self.state()
            .watching
            .get(shown)
            .copied()
            .unwrap_or_default()
    }

    pub fn keep_watching(&self, is_followed: impl Fn(&ShownFolder) -> bool) {
        self.state().watching.retain(|shown, _| is_followed(shown));
    }

    fn known(&self, shown: ShownFolder) -> Arc<ReadLock<Known>> {
        let mut state = self.state();
        Arc::clone(state.known.entry(shown).or_default())
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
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
    let known = daemon.worktrees().known(target.shown());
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

pub async fn changes(daemon: &Daemon, target: &Target) -> Result<Vec<Change>, GitError> {
    read(daemon, target, None).await?;
    let known = daemon.worktrees().known(target.shown());
    let known = known.lock().await;
    let good = known.good.as_deref();
    let files = good.map(|good| good.snapshot.reading.files.values());
    let changes = files.into_iter().flatten().map(|file| file.change.clone());
    Ok(changes.collect())
}

pub async fn changed_paths(daemon: &Daemon, target: &Target) -> Result<Vec<String>, GitError> {
    let changes = changes(daemon, target).await?;
    Ok(changes.into_iter().map(|change| change.path).collect())
}

pub async fn files_digest(daemon: &Daemon, target: &Target) -> Option<String> {
    let known = daemon.worktrees().known(target.shown());
    let known = known.lock().await;
    Some(known.good.as_deref()?.snapshot.reading.files_digest())
}

pub async fn story_inputs(daemon: &Daemon, target: &Target) -> Result<StoryInputs, GitError> {
    read(daemon, target, None).await?;
    let known = daemon.worktrees().known(target.shown());
    let known = known.lock().await;
    let good = known.good.as_deref();
    Ok(good.map(|good| good.story.clone()).unwrap_or_default())
}

pub async fn read_if_not_followed(daemon: &Daemon, target: &Target) -> Result<(), GitError> {
    let live = daemon.worktrees();
    let shown = target.shown();
    let is_followed = live.state().watching.contains_key(&shown);
    if !is_followed || !live.stories.has(&shown) {
        read(daemon, target, None).await?;
    }
    Ok(())
}

pub async fn read(
    daemon: &Daemon,
    target: &Target,
    asking: Option<ConnectionId>,
) -> Result<LatestRead, GitError> {
    read_in(daemon, target, Scope::Everything, asking).await
}

pub struct FirstRead(GoodRead);

pub async fn read_first(daemon: &Daemon, target: &Target) -> Result<FirstRead, GitError> {
    let read = read_again(daemon, target, Scope::Everything, None).await;
    read.map(FirstRead)
}

pub async fn show_first(daemon: &Daemon, target: &Target, read: FirstRead) {
    let live = daemon.worktrees();
    live.forget(&target.shown());
    let known = live.known(target.shown());
    let mut known = known.lock().await;
    tell_viewers(daemon, target, &mut known, Arc::new(read.0), None);
}

pub async fn read_in(
    daemon: &Daemon,
    target: &Target,
    scope: Scope,
    asking: Option<ConnectionId>,
) -> Result<LatestRead, GitError> {
    let live = daemon.worktrees();
    let known = live.known(target.shown());
    let mut known = known.lock().await;
    let mut target = target.clone();
    let mut read = read_again(daemon, &target, scope, known.good.clone()).await;
    let just_failed = known.failing.is_none();
    if just_failed && matches!(read, Err(GitError::Failed { .. })) {
        let git = daemon.git().await;
        if let Some(started_again) = start_again_if_lost(daemon, &git, &target).await {
            target = started_again;
            read = read_again(daemon, &target, Scope::Everything, None).await;
        }
    }
    let target = &target;
    let good = match read {
        Ok(good) => {
            known.failing = None;
            Arc::new(good)
        }
        Err(error) => {
            if just_failed {
                tracing::warn!(%error, worktree = %target.worktree.display(), "can't read a worktree's changes");
            }
            known.fail(git_failure_in(daemon, &target.repo, &error));
            known.good.take().ok_or(error)?
        }
    };
    if !good.can_redo && !good.snapshot.reading.is_gone {
        first_write::cant_redo(daemon, target);
    }
    let worktree = tell_viewers(daemon, target, &mut known, good, asking);
    Ok(LatestRead {
        worktree,
        failure: known
            .failing
            .as_ref()
            .map(|failing| failing.read.error.clone()),
    })
}

fn tell_viewers(
    daemon: &Daemon,
    target: &Target,
    known: &mut Known,
    good: Arc<GoodRead>,
    asking: Option<ConnectionId>,
) -> Worktree {
    let live = daemon.worktrees();
    let watching = live.watching(&target.shown());
    let worktree = worktree_of(target, &good, known.shown_failure(), watching);
    let is_story_news = live
        .stories
        .keep(target.shown(), change_of(target, &worktree, &good.story));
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
    worktree
}

async fn read_again(
    daemon: &Daemon,
    target: &Target,
    scope: Scope,
    before: Option<Arc<GoodRead>>,
) -> Result<GoodRead, GitError> {
    let git = daemon.git().await;
    let copies = copies_of(daemon, &git, target)?;
    let reads = target.clone();
    let known_values = daemon.secret_values();
    let home = daemon.config().home.clone();
    let story = target.merged_story(&home);
    let read = tokio::task::spawn_blocking(move || {
        let before = before.as_deref();
        if reads.is_plain() {
            let read = GoodRead::in_your_folder(&git, copies.as_deref(), &reads, scope, before)?;
            let is_scratch = scratch::holds(&home, &reads.worktree);
            return Ok(GoodRead {
                can_be_a_repo: read.can_be_a_repo && !is_scratch,
                ..read
            });
        }
        match (&reads.merged, &reads.pull_request) {
            (Some(work), _) => GoodRead::merged(&git, &reads, work, before, story.as_deref()),
            (None, Some(theirs)) => GoodRead::in_a_pull_request(&git, &reads, theirs, before),
            (None, None) => GoodRead::on_disk(&git, &reads, before, &known_values),
        }
    });
    read.await
        .unwrap_or_else(|error| Err(GitError::Io(error.into())))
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
        branch: (!target.is_plain()).then(|| target.branch.clone()),
        since: target.since.clone(),
        base: target.base.clone(),
        head: if reading.head.is_empty() {
            target.base.clone()
        } else {
            reading.head.clone()
        },
        files: snapshot.files(),
        more_files: snapshot.more_files(),
        left_out: reading
            .left_out
            .iter()
            .take(MAX_LEFT_OUT)
            .map(left_out)
            .collect(),
        more_left_out: more_than_shown(reading.left_out.len()),
        can_redo: good.can_redo,
        can_be_a_repo: good.can_be_a_repo,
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

fn can_be_a_repo(git: &Git, folder: &Path) -> bool {
    let repo = fs::canonicalize(folder)
        .map_err(GitError::Files)
        .and_then(|folder| RepoNow::of(git, &folder));
    repo.is_ok_and(|repo| repo.can_get_a_first_commit())
}

fn left_out(one: &copies::LeftOut) -> LeftOut {
    LeftOut {
        path: one.path.to_string_lossy().into_owned(),
        why: one.why,
    }
}

fn more_than_shown(count: usize) -> u32 {
    u32::try_from(count.saturating_sub(MAX_LEFT_OUT)).unwrap_or(u32::MAX)
}
