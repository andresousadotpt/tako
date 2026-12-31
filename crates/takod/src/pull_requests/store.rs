use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tako_protocol::pull_request::{
    CheckedSummary, Draft, EndedPullRequest, MergedWithNoPr, OpenedPullRequest, PullRequests,
    SummaryCheck,
};
use tako_protocol::session::UncommittedWorktree;
use tako_protocol::types::{PullRequestsEnded, SessionId};
use tokio::sync::Mutex as Turn;

use super::check::{Facts, Running, SavedCheck};
use super::clean_up::is_merged;
use super::file::{self, Saved, SavedRepo};
use super::merged_log;
use super::scan::IdKey;
use crate::sessions::SESSIONS;
use crate::worktrees::snapshot::milliseconds_now;

struct Known {
    saved: Saved,
    turn: Arc<Turn<()>>,
    is_sending: bool,
    told: Draft,
    passed_secrets: BTreeSet<String>,
    left_worktrees: Vec<UncommittedWorktree>,
    check: CheckState,
}

#[derive(Default)]
struct CheckState {
    facts: Facts,
    running: Option<Running>,
    has_failed: bool,
    last_run: u64,
}

#[derive(Default)]
struct State {
    known: HashMap<SessionId, Known>,
    id_key: Option<IdKey>,
}

pub struct PullRequestStore {
    home: PathBuf,
    sessions: PathBuf,
    state: Mutex<State>,
}

impl PullRequestStore {
    pub fn new(home: &Path) -> PullRequestStore {
        PullRequestStore {
            home: home.to_path_buf(),
            sessions: home.join(SESSIONS),
            state: Mutex::default(),
        }
    }

    pub fn turn(&self, session: &SessionId) -> Arc<Turn<()>> {
        self.with(session, |known| Arc::clone(&known.turn))
    }

    pub fn saved(&self, session: &SessionId) -> Saved {
        self.with(session, |known| known.saved.clone())
    }

    pub fn change(&self, session: &SessionId, change: impl FnOnce(&mut Saved)) {
        self.with(session, |known| {
            let before = known.saved.clone();
            change(&mut known.saved);
            if known.saved == before {
                return;
            }
            if let Err(error) = file::write(&self.sessions, session, &known.saved) {
                tracing::warn!(%error, %session, "can't write a pull requests file");
            }
            let mut merged = known.saved.merged();
            let known_before = before.merged();
            merged.retain(|one| !known_before.contains(one));
            merged_log::add(&self.home, &merged);
        });
    }

    pub fn set_sending(&self, session: &SessionId, is_sending: bool) {
        self.with(session, |known| known.is_sending = is_sending);
    }

    pub fn is_sending(&self, session: &SessionId) -> bool {
        self.with(session, |known| known.is_sending)
    }

    pub fn pass_secrets(&self, session: &SessionId, ids: Vec<String>) {
        self.with(session, |known| known.passed_secrets.extend(ids));
    }

    pub fn is_passed(&self, session: &SessionId, id: &str) -> bool {
        self.with(session, |known| known.passed_secrets.contains(id))
    }

    pub fn start_check(&self, session: &SessionId, start: impl FnOnce(u64) -> Running) {
        self.with(session, |known| {
            let check = &mut known.check;
            if check.running.is_some() {
                return;
            }
            check.last_run += 1;
            check.has_failed = false;
            check.running = Some(start(check.last_run));
        });
    }

    pub fn take_check(&self, session: &SessionId) -> Option<Running> {
        self.with(session, |known| known.check.running.take())
    }

    pub fn take_every_check(&self) -> Vec<Running> {
        let mut state = self.state();
        let known = state.known.values_mut();
        known
            .filter_map(|known| known.check.running.take())
            .collect()
    }

    pub fn end_check(&self, session: &SessionId, run: u64, checked: Option<SavedCheck>) {
        let was_running = self.with(session, |known| {
            let check = &mut known.check;
            let ended = check.running.take_if(|running| running.run == run);
            check.has_failed = ended.is_some() && checked.is_none();
            ended.is_some()
        });
        if let Some(checked) = checked.filter(|_| was_running) {
            self.change(session, |saved| saved.check = Some(checked));
        }
    }

    pub fn tell(&self, session: &SessionId, draft: Draft, facts: Facts) -> PullRequests {
        self.with(session, |known| {
            known.check.facts = facts;
            let last = known.told.revision;
            let as_before = Draft {
                revision: last,
                ..draft
            };
            if known.told != as_before {
                known.told = Draft {
                    revision: milliseconds_now().max(last + 1),
                    ..as_before
                };
            }
            told(session, known)
        })
    }

    pub fn last_told(&self, session: &SessionId) -> PullRequests {
        self.with(session, |known| told(session, known))
    }

    pub fn load(&self, sessions: &[SessionId]) {
        for session in sessions {
            self.with(session, |known| {
                merged_log::add(&self.home, &known.saved.merged());
            });
        }
    }

    pub fn open_ones(&self) -> Vec<(SessionId, OpenedPullRequest)> {
        let state = self.state();
        let at_rest = state.known.iter().filter(|(_, known)| !known.is_sending);
        at_rest
            .flat_map(|(session, known)| {
                let open = known
                    .saved
                    .repos
                    .iter()
                    .filter_map(SavedRepo::open_pull_request);
                open.map(|opened| (session.clone(), opened.clone()))
            })
            .collect()
    }

    pub fn merged_worktrees(&self) -> Vec<(SessionId, PathBuf)> {
        let state = self.state();
        let at_rest = state.known.iter().filter(|(_, known)| !known.is_sending);
        at_rest
            .flat_map(|(session, known)| {
                let repos = known.saved.repos.iter();
                let to_remove = repos.filter(|repo| is_merged(repo) && !repo.keeps_worktree);
                to_remove.map(|repo| (session.clone(), repo.worktree.clone()))
            })
            .collect()
    }

    pub fn keeps_worktree(&self, session: &SessionId, worktree: &Path) -> bool {
        self.with(session, |known| {
            let repo = known.saved.repo(worktree);
            repo.is_some_and(|repo| repo.keeps_worktree)
        })
    }

    pub fn leave_worktree(
        &self,
        session: &SessionId,
        worktree: &Path,
        left: Option<UncommittedWorktree>,
    ) -> bool {
        self.with(session, |known| {
            let before = known.left_worktrees.clone();
            known
                .left_worktrees
                .retain(|work| work.worktree != worktree);
            known.left_worktrees.extend(left);
            known.left_worktrees != before
        })
    }

    pub fn ended(&self) -> Vec<(SessionId, PullRequestsEnded)> {
        let state = self.state();
        let known = state.known.iter();
        known
            .filter_map(|(session, known)| Some((session.clone(), known.saved.how_all_ended()?)))
            .collect()
    }

    pub fn forget(&self, session: &SessionId) {
        self.state().known.remove(session);
    }

    pub fn id_key(&self) -> Result<IdKey, getrandom::Error> {
        let mut state = self.state();
        if let Some(key) = state.id_key {
            return Ok(key);
        }
        let mut key = IdKey::default();
        getrandom::fill(&mut key)?;
        state.id_key = Some(key);
        Ok(key)
    }

    fn with<T>(&self, session: &SessionId, work: impl FnOnce(&mut Known) -> T) -> T {
        let mut state = self.state();
        let known = state.known.entry(session.clone()).or_insert_with(|| Known {
            saved: file::read(&self.sessions, session),
            turn: Arc::default(),
            is_sending: false,
            told: Draft::default(),
            passed_secrets: BTreeSet::new(),
            left_worktrees: Vec::new(),
            check: CheckState::default(),
        });
        work(known)
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn told(session: &SessionId, known: &Known) -> PullRequests {
    PullRequests {
        session: session.clone(),
        draft: known.told.clone(),
        check: check_of(known),
        sending: known.is_sending,
        progress: known.saved.progress.clone(),
        pull_requests: in_draft_order(known),
        ended: known.saved.repos.iter().filter_map(ended_one).collect(),
        host_checks: known
            .saved
            .repos
            .iter()
            .filter_map(SavedRepo::host_checks)
            .cloned()
            .collect(),
        left_worktrees: known.left_worktrees.clone(),
        merged_with_no_pr: known.saved.repos.iter().filter_map(merged_one).collect(),
    }
}

fn check_of(known: &Known) -> SummaryCheck {
    let result = known.saved.check.as_ref().map(|saved| CheckedSummary {
        summary: saved.summary.clone(),
        files_changed: known.check.facts.files_changed,
        findings: saved.findings.clone(),
    });
    SummaryCheck {
        cant_check: known.check.facts.cant_check.clone(),
        is_running: known.check.running.is_some(),
        has_failed: known.check.has_failed,
        result,
    }
}

fn ended_one(repo: &SavedRepo) -> Option<EndedPullRequest> {
    let ended = repo.ended.as_ref()?;
    Some(EndedPullRequest {
        url: repo.pull_request.as_ref()?.url.clone(),
        how: ended.how,
        at: ended.at.clone(),
    })
}

fn merged_one(repo: &SavedRepo) -> Option<MergedWithNoPr> {
    let merge = repo.merge()?;
    Some(MergedWithNoPr {
        worktree: repo.worktree.clone(),
        repo: merge.repo.clone(),
        base: merge.base.branch.clone(),
    })
}

fn in_draft_order(known: &Known) -> Vec<OpenedPullRequest> {
    let rows = &known.told.repos;
    let place = |opened: &OpenedPullRequest| {
        rows.iter()
            .position(|row| row.worktree == opened.worktree)
            .unwrap_or(rows.len())
    };
    let mut opened: Vec<OpenedPullRequest> = known
        .saved
        .repos
        .iter()
        .filter_map(|repo| repo.pull_request.clone())
        .collect();
    opened.sort_by_key(place);
    opened
}

#[cfg(test)]
mod tests {
    use tako_protocol::git_host::HostType;
    use tako_protocol::pull_request::PullRequestEnd;
    use tako_protocol::storage::RepoId;

    use super::*;
    use crate::pull_requests::file::Ended;

    fn retry() -> SessionId {
        SessionId("retry".to_string())
    }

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

    fn draft(summary: &str) -> Draft {
        Draft {
            summary: summary.to_string(),
            ..Draft::default()
        }
    }

    #[test]
    fn a_draft_gets_a_new_revision_only_when_it_changes() {
        let home = tempfile::tempdir().unwrap();
        let store = PullRequestStore::new(home.path());
        let first = store
            .tell(&retry(), draft("One"), Facts::default())
            .draft
            .revision;
        assert!(first > 0);
        assert_eq!(
            store
                .tell(&retry(), draft("One"), Facts::default())
                .draft
                .revision,
            first
        );
        let second = store
            .tell(&retry(), draft("Two"), Facts::default())
            .draft
            .revision;
        assert!(second > first);
        assert_eq!(store.last_told(&retry()).draft.revision, second);
    }

    #[test]
    fn a_change_survives_a_restart_and_forget_drops_the_rest() {
        let home = tempfile::tempdir().unwrap();
        let store = PullRequestStore::new(home.path());
        store.change(&retry(), |saved| saved.summary = "One".to_string());
        store.pass_secrets(&retry(), vec!["a".to_string()]);
        assert!(store.is_passed(&retry(), "a"));
        store.forget(&retry());
        assert!(!store.is_passed(&retry(), "a"));
        let restarted = PullRequestStore::new(home.path());
        assert_eq!(restarted.saved(&retry()).summary, "One");
    }

    #[test]
    fn a_merge_shows_after_a_restart_and_isnt_read_again() {
        let home = tempfile::tempdir().unwrap();
        let store = PullRequestStore::new(home.path());
        store.change(&retry(), |saved| {
            let repo = saved.repo_mut(Path::new("/w/api"));
            repo.pull_request = Some(opened());
        });
        assert_eq!(store.open_ones(), [(retry(), opened())]);
        assert_eq!(store.ended(), []);
        store.set_sending(&retry(), true);
        assert_eq!(store.open_ones(), []);
        store.set_sending(&retry(), false);
        store.change(&retry(), |saved| {
            saved.repo_mut(Path::new("/w/api")).ended = Some(Ended {
                how: PullRequestEnd::Merged,
                last_commit: "c0".to_string(),
                at: Some("2026-12-21T10:00:00Z".to_string()),
            });
        });
        let log = home.path().join("repos/github.com/acme/api/merged.jsonl");
        let line =
            "{\"at\":\"2026-12-21T10:00:00Z\",\"url\":\"https://github.com/acme/api/pull/12\"}\n";
        assert_eq!(std::fs::read_to_string(&log).unwrap(), line);
        std::fs::remove_file(&log).unwrap();
        let restarted = PullRequestStore::new(home.path());
        assert_eq!(restarted.ended(), []);
        restarted.load(&[retry()]);
        assert_eq!(std::fs::read_to_string(&log).unwrap(), line);
        let (session, ended) = restarted.ended().remove(0);
        assert_eq!((session, ended.how), (retry(), PullRequestEnd::Merged));
        assert_eq!(ended.at.as_deref(), Some("2026-12-21T10:00:00Z"));
        assert_eq!(restarted.open_ones(), []);
    }

    #[test]
    fn the_id_key_stays_the_same_until_takod_stops() {
        let home = tempfile::tempdir().unwrap();
        let store = PullRequestStore::new(home.path());
        let key = store.id_key().unwrap();
        assert_eq!(store.id_key().unwrap(), key);
        assert_ne!(PullRequestStore::new(home.path()).id_key().unwrap(), key);
    }
}
