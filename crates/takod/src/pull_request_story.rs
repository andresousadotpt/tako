mod load;
mod news;

pub use self::news::{LookAt, look_in_open_sessions};

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::pull_request::link::PullRequestLink;
use tako_protocol::pull_request::story::{
    PullRequestReadResult, PullRequestReading, ReadPullRequest,
};
use tako_protocol::types::{Empty, PullRequestsEnded, SessionId};

use self::load::Loaded;
use crate::daemon::Daemon;
use crate::git::Git;
use crate::git::pull_request::KeptPullRequest;
use crate::git_hosts::PullRequest;
use crate::params::field;
use crate::pull_requests::file::Ended;
use crate::sessions::file::SessionFile;
use crate::sessions::pull_request::{KnownCommits, PullRequestRecord};
use crate::sessions::title::MAX_TITLE;
use crate::sessions::{SESSIONS, check_folders};
use crate::story::plain_text;
use crate::worktree_methods::git_failed_in;
use crate::worktrees::live;
use crate::worktrees::place::is_missing;

const FOLDER: &str = "pull-request";

#[derive(Default)]
struct State {
    busy: HashSet<SessionId>,
    looked_at: HashMap<SessionId, Instant>,
}

#[derive(Default)]
pub struct PullRequestStories {
    state: Mutex<State>,
}

struct Busy {
    daemon: Arc<Daemon>,
    session: SessionId,
}

impl Busy {
    fn start(daemon: &Arc<Daemon>, session: &SessionId) -> Option<Busy> {
        let mut state = daemon.pull_request_stories().state();
        state.looked_at.insert(session.clone(), Instant::now());
        state.busy.insert(session.clone()).then(|| Busy {
            daemon: Arc::clone(daemon),
            session: session.clone(),
        })
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        let mut state = self.daemon.pull_request_stories().state();
        state.busy.remove(&self.session);
    }
}

impl PullRequestStories {
    fn was_looked_at_within(&self, session: &SessionId, time: Duration) -> bool {
        let state = self.state();
        let last = state.looked_at.get(session);
        last.is_some_and(|last| last.elapsed() < time)
    }

    pub fn forget(&self, session: &SessionId) {
        self.state().looked_at.remove(session);
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub fn start(daemon: &Arc<Daemon>) {
    for session in daemon.sessions_with_a_loading_pull_request() {
        start_loading(daemon, session, None);
    }
}

pub fn read(
    daemon: &Arc<Daemon>,
    params: Option<&Value>,
) -> Result<PullRequestReadResult, RpcError> {
    let url: String = field(params, "url")?;
    let link = PullRequestLink::parse(&url).ok_or_else(|| RpcError::invalid_params("url"))?;
    let session = daemon.open_session_for_a_pull_request(link)?;
    start_loading(daemon, session.clone(), None);
    Ok(PullRequestReadResult { session })
}

pub fn read_again(daemon: &Arc<Daemon>, params: Option<&Value>) -> Result<Empty, RpcError> {
    let session: SessionId = field(params, "session")?;
    let folder: Option<PathBuf> = field(params, "folder")?;
    if let Some(folder) = &folder {
        check_folders(std::slice::from_ref(folder))?;
    }
    let theirs = record_of(&daemon.session_file(&session)?)?;
    match theirs.reading {
        PullRequestReading::Loading => {}
        PullRequestReading::Done { .. } => news::look_now(daemon, session, theirs),
        _ => {
            set_reading(daemon, &session, PullRequestReading::Loading);
            start_loading(daemon, session, folder);
        }
    }
    Ok(Empty {})
}

pub async fn show_new_commits(
    daemon: Arc<Daemon>,
    params: Option<Value>,
) -> Result<Empty, RpcError> {
    let session: SessionId = field(params.as_ref(), "session")?;
    let mut newest = daemon.session_file(&session)?;
    let mut record = record_of(&newest)?;
    record.show_newest();
    let shown = record.commits.clone().map(|commits| commits.shown);
    newest.pull_request = Some(record);
    let Some(target) = live::pull_request(&newest) else {
        return Ok(Empty {});
    };
    let read = live::read_first(&daemon, &target)
        .await
        .map_err(|error| git_failed_in(&daemon, &target.repo, &error))?;
    let file = daemon.change_session(&session, |file| {
        if let (Some(theirs), Some(shown)) = (&mut file.pull_request, shown) {
            theirs.show(shown);
        }
    });
    if let Some(file) = file {
        keep_what_is_shown(&daemon, &file).await;
        live::show_first(&daemon, &target, read).await;
    }
    Ok(Empty {})
}

fn record_of(file: &SessionFile) -> Result<PullRequestRecord, RpcError> {
    let theirs = file.pull_request.clone();
    theirs.ok_or_else(|| RpcError::not_found("pull request", &file.session.0))
}

fn start_loading(daemon: &Arc<Daemon>, session: SessionId, chosen: Option<PathBuf>) {
    let Some(busy) = Busy::start(daemon, &session) else {
        return;
    };
    let daemon = Arc::clone(daemon);
    tokio::spawn(async move {
        let loaded = load::load(&daemon, &session, chosen).await;
        drop(busy);
        match loaded {
            Ok(loaded) => finish(&daemon, &session, loaded).await,
            Err(stopped) => set_reading(&daemon, &session, stopped),
        }
    });
}

fn set_reading(daemon: &Daemon, session: &SessionId, reading: PullRequestReading) {
    daemon.change_session(session, |file| {
        if let Some(theirs) = &mut file.pull_request {
            theirs.reading = reading;
        }
    });
}

async fn finish(daemon: &Arc<Daemon>, session: &SessionId, loaded: Loaded) {
    let read = read_from(daemon, session, &loaded.link, &loaded.pull_request);
    let pull_request = Box::new(read);
    let changed = daemon.change_session(session, |file| {
        if let Some(theirs) = &mut file.pull_request {
            theirs.reading = PullRequestReading::Done { pull_request };
            theirs.commits = Some(KnownCommits {
                shown: loaded.commits.clone(),
                newest: loaded.commits.clone(),
            });
        }
    });
    match changed {
        Some(file) => show_again(daemon, &file).await,
        None => {
            let git = daemon.git().await;
            forget_commits(git, session.clone(), loaded.link.number, loaded.folder).await;
        }
    }
}

fn read_from(
    daemon: &Daemon,
    session: &SessionId,
    link: &PullRequestLink,
    pull_request: &PullRequest,
) -> ReadPullRequest {
    let known_values = daemon.secret_values();
    let short = |text: &str| plain_text(text, MAX_TITLE, &known_values).unwrap_or_default();
    let title = plain_text(&pull_request.title, MAX_TITLE, &known_values);
    let ended = Ended::of(pull_request);
    ReadPullRequest {
        worktree: daemon
            .config()
            .home
            .join(SESSIONS)
            .join(&session.0)
            .join(FOLDER),
        title: title.unwrap_or_else(|| format!("{} #{}", link.project, link.number)),
        author: pull_request.author.as_deref().map(short),
        base: short(&pull_request.base),
        branch: short(&pull_request.branch),
        ended: ended.map(|ended| PullRequestsEnded {
            how: ended.how,
            at: ended.at,
        }),
        new_commits: 0,
        commits_replaced: false,
        fetch_failed: None,
    }
}

async fn show_again(daemon: &Arc<Daemon>, file: &SessionFile) {
    let Some(target) = live::pull_request(file) else {
        return;
    };
    daemon.worktrees().forget(&target.shown());
    if let Err(error) = live::read(daemon, &target, None).await {
        tracing::warn!(%error, session = %file.session, "can't read the change of a pull request");
    }
}

async fn keep_what_is_shown(daemon: &Daemon, file: &SessionFile) {
    let Some(theirs) = &file.pull_request else {
        return;
    };
    let (Some(place), Some(commits)) = (theirs.place.clone(), theirs.commits.clone()) else {
        return;
    };
    let git = daemon.git().await;
    let (session, number) = (file.session.clone(), theirs.link.number);
    in_background("can't keep the commits of a pull request", move || {
        let kept = KeptPullRequest {
            git: &git,
            folder: &place.folder,
            session: &session,
            number,
        };
        kept.show(&commits.shown.head)
    })
    .await;
}

pub async fn forget_commits_of(daemon: &Daemon, file: &SessionFile) {
    let Some(theirs) = &file.pull_request else {
        return;
    };
    if let Some(place) = &theirs.place {
        let git = daemon.git().await;
        let number = theirs.link.number;
        forget_commits(git, file.session.clone(), number, place.folder.clone()).await;
    }
}

async fn forget_commits(git: Git, session: SessionId, number: u64, folder: PathBuf) {
    if is_missing(&folder) {
        return;
    }
    in_background("can't forget the commits of a pull request", move || {
        let kept = KeptPullRequest {
            git: &git,
            folder: &folder,
            session: &session,
            number,
        };
        kept.forget()
    })
    .await;
}

async fn in_background(
    problem: &'static str,
    work: impl FnOnce() -> Result<(), crate::git::GitError> + Send + 'static,
) {
    if let Ok(Err(error)) = tokio::task::spawn_blocking(work).await {
        tracing::warn!(%error, problem);
    }
}
