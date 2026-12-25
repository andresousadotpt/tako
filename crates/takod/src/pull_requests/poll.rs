use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use futures::StreamExt;
use futures::stream;
use tako_protocol::pull_request::{HostChecks, OpenedPullRequest};
use tako_protocol::types::SessionId;
use tokio::time::{Instant, timeout_at};

use super::clean_up::CleanUps;
use super::ended;
use super::file::{Ended, SavedRepo};
use super::host_checks;
use super::merged_with_no_pr;
use super::send::tell_apps;
use crate::daemon::Daemon;
use crate::git_hosts::{HostError, Polled};
use crate::pull_request_story::{LookAt, look_in_open_sessions};

const LONGEST_WAIT: Duration = Duration::from_secs(600);
const READS_AT_ONCE: usize = 4;

#[derive(Default)]
struct Watch {
    etag: Option<String>,
    failures: u32,
    waits_until: Option<Instant>,
    checks_failed: bool,
}

impl Watch {
    fn is_due(&self, now: Instant) -> bool {
        self.waits_until.is_none_or(|until| until <= now)
    }

    fn answered(&mut self) {
        self.failures = 0;
        self.waits_until = None;
    }

    fn failed(&mut self, now: Instant, every: Duration) {
        self.failures = self.failures.saturating_add(1);
        self.waits_until = Some(now + wait_after(self.failures, every));
    }

    fn known(&mut self, checks: Option<Result<HostChecks, HostError>>) -> Option<HostChecks> {
        let failed_before = std::mem::take(&mut self.checks_failed);
        match checks? {
            Ok(checks) => Some(checks),
            Err(error) => {
                if !failed_before {
                    tracing::warn!(%error, "can't read the checks of a pull request");
                }
                self.checks_failed = true;
                None
            }
        }
    }
}

fn wait_after(failures: u32, every: Duration) -> Duration {
    let longer = every.saturating_mul(2_u32.saturating_pow(failures));
    longer.min(LONGEST_WAIT.max(every))
}

struct Answer {
    session: SessionId,
    opened: OpenedPullRequest,
    polled: Result<Polled, HostError>,
    checks: Option<Result<HostChecks, HostError>>,
}

pub fn start(daemon: &Arc<Daemon>) {
    tokio::spawn(keep_polling(Arc::clone(daemon)));
}

async fn keep_polling(daemon: Arc<Daemon>) {
    let every = daemon.config().poll_pull_requests_every;
    let mut watches: HashMap<String, Watch> = HashMap::new();
    let mut clean_ups = CleanUps::default();
    loop {
        let open = daemon.pull_requests().open_ones();
        watches.retain(|url, _| open.iter().any(|(_, opened)| opened.url == *url));
        let now = Instant::now();
        let due: Vec<_> = open
            .into_iter()
            .filter_map(|(session, opened)| {
                let watch = watches.entry(opened.url.clone()).or_default();
                watch
                    .is_due(now)
                    .then(|| read(&daemon, session, opened, watch.etag.clone()))
            })
            .collect();
        let mut answers = stream::iter(due).buffer_unordered(READS_AT_ONCE);
        while let Some(answer) = answers.next().await {
            if let Some(answer) = answer {
                let watch = watches.entry(answer.opened.url.clone()).or_default();
                take(&daemon, answer, watch, every).await;
            }
        }
        clean_up(&daemon, &mut clean_ups).await;
        look_in_open_sessions(&daemon, LookAt::Every);
        let next = Instant::now() + every;
        while let Ok(()) = timeout_at(next, daemon.worktrees().next_opened()).await {
            look_in_open_sessions(&daemon, LookAt::NotSeenLately);
            clean_up(&daemon, &mut clean_ups).await;
        }
    }
}

async fn clean_up(daemon: &Arc<Daemon>, clean_ups: &mut CleanUps) {
    let newly_merged = merged_with_no_pr::look_in_open_sessions(daemon).await;
    clean_ups.look_again_at(&newly_merged);
    clean_ups.run(daemon).await;
}

async fn read(
    daemon: &Arc<Daemon>,
    session: SessionId,
    opened: OpenedPullRequest,
    etag: Option<String>,
) -> Option<Answer> {
    let polled = ended::poll(daemon, &opened, etag).await?;
    let checks = match &polled {
        Ok(_) => host_checks::read(daemon, &opened).await,
        Err(_) => None,
    };
    Some(Answer {
        session,
        opened,
        polled,
        checks,
    })
}

async fn take(daemon: &Arc<Daemon>, answer: Answer, watch: &mut Watch, every: Duration) {
    let polled = match answer.polled {
        Ok(polled) => polled,
        Err(error) => {
            tracing::warn!(%error, "can't read a pull request");
            watch.failed(Instant::now(), every);
            return;
        }
    };
    watch.answered();
    let checks = watch.known(answer.checks);
    let (ended, etag) = match polled {
        Polled::NotModified => (None, watch.etag.clone()),
        Polled::Read { pull_request, etag } => (Ended::of(&pull_request), etag),
    };
    if remember(daemon, &answer.session, &answer.opened, ended, checks).await {
        watch.etag = etag;
    }
}

async fn remember(
    daemon: &Arc<Daemon>,
    session: &SessionId,
    opened: &OpenedPullRequest,
    ended: Option<Ended>,
    checks: Option<HostChecks>,
) -> bool {
    let is_deleted = || daemon.session_file(session).is_err();
    if is_deleted() {
        return true;
    }
    let store = daemon.pull_requests();
    let new_checks = checks.filter(|checks| {
        let saved = store.saved(session);
        let known = saved.repo(&opened.worktree);
        known.and_then(SavedRepo::host_checks) != Some(checks)
    });
    if ended.is_none() && new_checks.is_none() {
        return true;
    }
    let turn = store.turn(session);
    {
        let Ok(_no_push) = turn.try_lock() else {
            return false;
        };
        if is_deleted() {
            return true;
        }
        store.change(session, |saved| {
            let repo = saved.repo_mut(&opened.worktree);
            if ended.is_some() {
                repo.remember_the_answer(&opened.url, ended);
            }
            if new_checks.is_some() {
                repo.host_checks = new_checks;
            }
        });
    }
    tell_apps(daemon, session).await;
    true
}

#[cfg(test)]
mod tests {
    use tako_protocol::git_host::HostType;
    use tako_protocol::pull_request::PullRequestEnd;
    use tako_protocol::storage::RepoId;

    use super::*;
    use crate::config::Config;
    use crate::layout;

    fn opened() -> OpenedPullRequest {
        OpenedPullRequest {
            worktree: "/w/api".into(),
            repo: RepoId("github.com/acme/api".to_string()),
            project: "acme/api".to_string(),
            host_type: HostType::Github,
            number: 12,
            url: "https://github.com/acme/api/pull/12".to_string(),
            title: "Answer a retry once".to_string(),
            base: "main".to_string(),
            branch: "tako/retry".to_string(),
            commit: "c0".to_string(),
        }
    }

    fn merged() -> Option<Ended> {
        Some(Ended {
            how: PullRequestEnd::Merged,
            last_commit: "c0".to_string(),
            at: None,
        })
    }

    #[tokio::test]
    async fn a_merge_during_a_push_waits_for_the_next_read() {
        let home = tempfile::tempdir().unwrap();
        layout::create(home.path()).unwrap();
        let folder = tempfile::tempdir().unwrap();
        let daemon = Arc::new(Daemon::new(Config::new(home.path().to_path_buf())));
        let folders = vec![folder.path().to_path_buf()];
        let session = daemon.open_session(folders, None).unwrap();
        let store = daemon.pull_requests();
        store.change(&session, |saved| {
            saved.repo_mut(&opened().worktree).pull_request = Some(opened());
        });
        let turn = store.turn(&session);
        let push = turn.lock().await;
        assert!(!remember(&daemon, &session, &opened(), merged(), None).await);
        assert_eq!(store.open_ones().len(), 1);
        drop(push);
        assert!(remember(&daemon, &session, &opened(), merged(), None).await);
        assert_eq!(store.open_ones(), []);
    }

    #[tokio::test]
    async fn a_late_answer_writes_no_file_for_a_deleted_session() {
        let home = tempfile::tempdir().unwrap();
        let daemon = Arc::new(Daemon::new(Config::new(home.path().to_path_buf())));
        let deleted = SessionId("retry".to_string());
        assert!(remember(&daemon, &deleted, &opened(), merged(), None).await);
        assert!(!home.path().join("sessions").exists());
    }

    #[test]
    fn waits_twice_as_long_after_each_failure_up_to_10_minutes() {
        let minutes = |failures| wait_after(failures, Duration::from_secs(60)).as_secs() / 60;
        assert_eq!([1, 2, 3, 4, 40].map(minutes), [2, 4, 8, 10, 10]);
    }

    #[test]
    fn an_answer_ends_the_longer_wait() {
        let now = Instant::now();
        let mut watch = Watch::default();
        assert!(watch.is_due(now));
        watch.failed(now, Duration::from_secs(60));
        assert!(!watch.is_due(now + Duration::from_secs(119)));
        assert!(watch.is_due(now + Duration::from_secs(120)));
        watch.answered();
        assert!(watch.is_due(now));
    }
}
