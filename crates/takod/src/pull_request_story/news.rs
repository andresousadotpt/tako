use std::collections::BTreeSet;
use std::sync::Arc;

use tako_protocol::git_host::HostType;
use tako_protocol::pull_request::PullRequestEnd;
use tako_protocol::pull_request::story::{PullRequestReading, ReadPullRequest};
use tako_protocol::types::SessionId;

use super::load::Theirs;
use super::{Busy, keep_what_is_shown, read_from, show_again};
use crate::daemon::Daemon;
use crate::git::pull_request::Commits;
use crate::git_hosts::repo_host::{self, SSH};
use crate::git_hosts::{Polled, PullRequest, PullRequestId};
use crate::repo_folder::RepoFolder;
use crate::sessions::pull_request::{KnownCommits, PullRequestRecord};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LookAt {
    Every,
    NotSeenLately,
}

struct News {
    pull_request: PullRequest,
    newest: Commits,
    new_commits: u32,
    fetch_failed: Option<String>,
}

pub fn look_in_open_sessions(daemon: &Arc<Daemon>, look_at: LookAt) {
    let every = daemon.config().poll_pull_requests_every;
    let open: BTreeSet<SessionId> = daemon.worktrees().viewed_sessions().into_iter().collect();
    for session in open {
        let was_seen = daemon
            .pull_request_stories()
            .was_looked_at_within(&session, every);
        if look_at == LookAt::NotSeenLately && was_seen {
            continue;
        }
        if let Some(record) = still_changes(daemon, &session) {
            look_now(daemon, session, record);
        }
    }
}

pub fn look_now(daemon: &Arc<Daemon>, session: SessionId, record: PullRequestRecord) {
    if let Some(busy) = Busy::start(daemon, &session) {
        tokio::spawn(look(Arc::clone(daemon), session, record, busy));
    }
}

fn still_changes(daemon: &Daemon, session: &SessionId) -> Option<PullRequestRecord> {
    let record = daemon.session_file(session).ok()?.pull_request?;
    let read = record.done()?;
    let ended = read.ended.as_ref();
    let is_merged = ended.is_some_and(|ended| ended.how == PullRequestEnd::Merged);
    let lacks_commits = read.fetch_failed.is_some();
    (!is_merged || lacks_commits).then_some(record)
}

async fn look(daemon: Arc<Daemon>, session: SessionId, record: PullRequestRecord, _busy: Busy) {
    if let Some(news) = read_news(&daemon, &session, &record).await {
        tell(&daemon, &session, &record, news).await;
    }
}

async fn read_news(
    daemon: &Arc<Daemon>,
    session: &SessionId,
    record: &PullRequestRecord,
) -> Option<News> {
    let folder = record.place.clone()?.folder;
    let repo_folder = RepoFolder::open(Arc::clone(daemon), folder).await;
    let (record, session) = (record.clone(), session.clone());
    let news = move || {
        let id = PullRequestId::of(&record.link)?;
        let folder = &repo_folder.folder;
        let remote = repo_host::remote_of(&repo_folder.git, SSH.as_ref(), folder, &id.repo);
        let theirs = Theirs {
            remote: remote.ok().flatten()?,
            session,
            id,
            repo_folder,
        };
        theirs.news(&record)
    };
    tokio::task::spawn_blocking(news).await.ok().flatten()
}

impl Theirs {
    fn news(&self, record: &PullRequestRecord) -> Option<News> {
        let known = record.commits.as_ref()?;
        let host_type = repo_host::known_type(&self.id.repo.host).unwrap_or(record.link.host_type);
        let driver = self.repo_folder.driver(host_type)?;
        let polled = driver
            .read(&self.id, None)
            .inspect_err(|error| tracing::warn!(%error, "can't look for news of a pull request"));
        let Polled::Read { pull_request, .. } = polled.ok()? else {
            return None;
        };
        let (newest, fetch_failed) = if has_moved(&pull_request, record.done()?, &known.newest) {
            self.fetch_news(host_type, &pull_request, &known.newest)?
        } else {
            (known.newest.clone(), None)
        };
        let new_commits = self
            .kept()
            .count_new(&known.shown, &newest)
            .inspect_err(|error| tracing::warn!(%error, "can't count new commits"));
        Some(News {
            new_commits: new_commits.ok()?,
            pull_request: *pull_request,
            newest,
            fetch_failed,
        })
    }

    fn fetch_news(
        &self,
        host_type: HostType,
        pull_request: &PullRequest,
        known: &Commits,
    ) -> Option<(Commits, Option<String>)> {
        let is_compared = pull_request.base_commit.is_some();
        match self.fetch(host_type, pull_request) {
            Ok(newest) => Some((newest, None)),
            Err(PullRequestReading::Failed { output })
                if is_compared && pull_request.commit != known.head =>
            {
                Some((known.clone(), Some(output)))
            }
            Err(_) => {
                tracing::warn!("can't fetch the newest base of a pull request");
                None
            }
        }
    }
}

fn has_moved(now: &PullRequest, before: &ReadPullRequest, newest: &Commits) -> bool {
    now.commit != newest.head || now.base != before.base
}

async fn tell(daemon: &Arc<Daemon>, session: &SessionId, before: &PullRequestRecord, news: News) {
    let mut record = before.clone();
    let mut theirs = read_from(daemon, session, &record.link, &news.pull_request);
    let shown = before.commits.as_ref().map(|known| &known.shown.head);
    let has_other_commits = shown.is_some_and(|shown| *shown != news.newest.head);
    if let Some(output) = &news.fetch_failed
        && let Some(before) = before.done()
    {
        theirs.fetch_failed = Some(tako_redact::redact(output, &daemon.secret_values()));
        theirs.base.clone_from(&before.base);
    }
    theirs.new_commits = news.new_commits;
    theirs.commits_replaced = has_other_commits && news.new_commits == 0;
    record.reading = PullRequestReading::Done {
        pull_request: Box::new(theirs),
    };
    record.commits = before.commits.clone().map(|known| KnownCommits {
        newest: news.newest,
        ..known
    });
    if !has_other_commits {
        record.show_newest();
    }
    let is_still_true = daemon
        .session_file(session)
        .is_ok_and(|file| file.pull_request.as_ref() == Some(before));
    if !is_still_true || record == *before {
        return;
    }
    let shows_other_commits = record.commits.as_ref().map(|known| &known.shown)
        != before.commits.as_ref().map(|known| &known.shown);
    let changes_the_story = shows_other_commits
        || record.done().map(|read| &read.title) != before.done().map(|read| &read.title);
    let changed = daemon.change_session(session, |file| file.pull_request = Some(record));
    let Some(file) = changed.filter(|_| changes_the_story) else {
        return;
    };
    if shows_other_commits {
        keep_what_is_shown(daemon, &file).await;
    }
    show_again(daemon, &file).await;
}
