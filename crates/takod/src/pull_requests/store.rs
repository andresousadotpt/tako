use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tako_protocol::pull_request::{Draft, OpenedPullRequest, PullRequests};
use tako_protocol::types::SessionId;
use tokio::sync::Mutex as Turn;

use super::file::{self, Saved};
use super::scan::IdKey;
use crate::sessions::SESSIONS;
use crate::worktrees::snapshot::milliseconds_now;

struct Known {
    saved: Saved,
    turn: Arc<Turn<()>>,
    is_sending: bool,
    told: Draft,
    passed_secrets: BTreeSet<String>,
}

#[derive(Default)]
struct State {
    known: HashMap<SessionId, Known>,
    id_key: Option<IdKey>,
}

pub struct PullRequestStore {
    sessions: PathBuf,
    state: Mutex<State>,
}

impl PullRequestStore {
    pub fn new(home: &Path) -> PullRequestStore {
        PullRequestStore {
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
        });
    }

    pub fn set_sending(&self, session: &SessionId, is_sending: bool) {
        self.with(session, |known| known.is_sending = is_sending);
    }

    pub fn pass_secrets(&self, session: &SessionId, ids: Vec<String>) {
        self.with(session, |known| known.passed_secrets.extend(ids));
    }

    pub fn is_passed(&self, session: &SessionId, id: &str) -> bool {
        self.with(session, |known| known.passed_secrets.contains(id))
    }

    pub fn tell(&self, session: &SessionId, draft: Draft) -> PullRequests {
        self.with(session, |known| {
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
        sending: known.is_sending,
        progress: known.saved.progress.clone(),
        pull_requests: in_draft_order(known),
    }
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
    use super::*;

    fn retry() -> SessionId {
        SessionId("retry".to_string())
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
        let first = store.tell(&retry(), draft("One")).draft.revision;
        assert!(first > 0);
        assert_eq!(store.tell(&retry(), draft("One")).draft.revision, first);
        let second = store.tell(&retry(), draft("Two")).draft.revision;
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
    fn the_id_key_stays_the_same_until_takod_stops() {
        let home = tempfile::tempdir().unwrap();
        let store = PullRequestStore::new(home.path());
        let key = store.id_key().unwrap();
        assert_eq!(store.id_key().unwrap(), key);
        assert_ne!(PullRequestStore::new(home.path()).id_key().unwrap(), key);
    }
}
