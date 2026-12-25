mod listing;

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use tako_protocol::types::SessionId;
use tako_protocol::worktree::Worktree;

pub use self::listing::{CantList, Listing, WhyNot};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OlderChanges {
    pub cant: CantList,
    pub read_at: String,
    pub is_loading: bool,
}

#[derive(Debug, Default)]
pub struct LiveWorktrees {
    sessions: BTreeMap<SessionId, BTreeMap<PathBuf, Worktree>>,
    listings: BTreeMap<SessionId, Listing>,
    unanswered: BTreeMap<SessionId, CantList>,
    loading_again: BTreeSet<SessionId>,
}

impl LiveWorktrees {
    pub fn of(&self, session: &SessionId) -> impl Iterator<Item = &Worktree> {
        self.sessions
            .get(session)
            .into_iter()
            .flat_map(BTreeMap::values)
    }

    pub fn clear(&mut self) {
        self.sessions.clear();
        self.listings.clear();
        self.unanswered.clear();
        self.loading_again.clear();
    }

    pub fn listing(&self, session: &SessionId) -> Option<&Listing> {
        self.listings.get(session)
    }

    pub fn are_listed(&self, session: &SessionId) -> bool {
        self.listing(session) == Some(&Listing::Listed)
    }

    pub fn older_changes(&self, session: &SessionId) -> Option<OlderChanges> {
        let failed = self.of(session).find_map(|worktree| {
            let failed = worktree.failed.as_ref()?;
            Some((CantList::from_read(failed), worktree.read_at.clone()))
        });
        let unanswered = || {
            let last_heard = self.of(session).map(|worktree| &worktree.read_at).max()?;
            Some((self.unanswered.get(session)?.clone(), last_heard.clone()))
        };
        let (cant, read_at) = failed.or_else(unanswered)?;
        Some(OlderChanges {
            cant,
            read_at,
            is_loading: self.loading_again.contains(session),
        })
    }

    pub fn start_listing(&mut self, session: &SessionId) -> bool {
        if self.are_listed(session) && self.older_changes(session).is_some() {
            return self.loading_again.insert(session.clone());
        }
        match self.listings.get_mut(session) {
            Some(listing @ Listing::Failed(_)) => {
                *listing = Listing::TryingAgain;
                true
            }
            Some(Listing::Listed | Listing::TryingAgain) | None => false,
        }
    }

    pub fn cant_list(&mut self, session: &SessionId, cant: CantList) {
        self.loading_again.remove(session);
        if self.are_listed(session) && self.of(session).next().is_some() {
            self.unanswered.insert(session.clone(), cant);
        } else {
            self.listings.insert(session.clone(), Listing::Failed(cant));
        }
    }

    pub fn list(&mut self, session: &SessionId, listed: Vec<Worktree>) {
        let mut known = self.sessions.remove(session).unwrap_or_default();
        let newest = listed
            .into_iter()
            .map(|worktree| {
                let known = known
                    .remove(&worktree.worktree)
                    .filter(|known| known.revision > worktree.revision);
                (worktree.worktree.clone(), known.unwrap_or(worktree))
            })
            .collect();
        self.sessions.insert(session.clone(), newest);
        self.listings.insert(session.clone(), Listing::Listed);
        self.unanswered.remove(session);
        self.loading_again.remove(session);
    }

    pub fn change(&mut self, worktree: Worktree) {
        self.unanswered.remove(&worktree.session);
        let known = self.sessions.entry(worktree.session.clone()).or_default();
        let is_older = known
            .get(&worktree.worktree)
            .is_some_and(|known| known.revision > worktree.revision);
        if !is_older {
            known.insert(worktree.worktree.clone(), worktree);
        }
    }
}

#[cfg(test)]
mod tests {
    use jiff::Timestamp;
    use tako_protocol::storage::RepoId;
    use tako_protocol::worktree::{FailedRead, GitFailedData, Watching};

    use super::*;

    fn session() -> SessionId {
        SessionId("api".to_string())
    }

    fn worktree(path: &str, revision: u64) -> Worktree {
        Worktree {
            worktree: PathBuf::from(path),
            session: session(),
            repo: RepoId("github.com/acme/api".to_string()),
            arms: Vec::new(),
            branch: Some("tako/api/writer".to_string()),
            since: None,
            base: "a".to_string(),
            head: "b".to_string(),
            files: Vec::new(),
            more_files: 0,
            left_out: Vec::new(),
            more_left_out: 0,
            can_redo: false,
            can_be_a_repo: false,
            revision,
            watching: Watching::Events,
            read_at: "2026-12-21T12:04:00Z".to_string(),
            failed: None,
        }
    }

    fn known(worktrees: &LiveWorktrees) -> Vec<(String, u64)> {
        worktrees
            .of(&session())
            .map(|worktree| {
                (
                    worktree.worktree.to_string_lossy().into_owned(),
                    worktree.revision,
                )
            })
            .collect()
    }

    #[test]
    fn a_change_that_comes_before_the_list_stays() {
        let mut worktrees = LiveWorktrees::default();
        worktrees.change(worktree("/w/api", 7));
        assert!(!worktrees.are_listed(&session()));
        worktrees.list(
            &session(),
            vec![worktree("/w/api", 5), worktree("/w/web", 5)],
        );
        assert_eq!(
            known(&worktrees),
            [("/w/api".to_string(), 7), ("/w/web".to_string(), 5)]
        );
    }

    fn no_answer() -> CantList {
        CantList {
            why: WhyNot::NoAnswer,
            at: Timestamp::UNIX_EPOCH,
        }
    }

    fn failing(path: &str, repo: &str) -> Worktree {
        Worktree {
            failed: Some(FailedRead {
                at: "2026-12-21T12:08:00Z".to_string(),
                error: GitFailedData {
                    command: Some("git status".to_string()),
                    exit: Some(128),
                    output: "fatal: bad object".to_string(),
                    repo: Some(RepoId(repo.to_string())),
                },
            }),
            ..worktree(path, 1)
        }
    }

    #[test]
    fn a_first_list_that_failed_waits_until_you_try_again() {
        let mut worktrees = LiveWorktrees::default();
        assert!(!worktrees.start_listing(&session()));
        assert_eq!(worktrees.listing(&session()), None);

        worktrees.cant_list(&session(), no_answer());
        let failed = Listing::Failed(no_answer());
        assert_eq!(worktrees.listing(&session()), Some(&failed));
        assert_eq!(worktrees.older_changes(&session()), None);

        assert!(worktrees.start_listing(&session()));
        assert!(!worktrees.start_listing(&session()));
        assert_eq!(worktrees.listing(&session()), Some(&Listing::TryingAgain));
        worktrees.list(&session(), vec![worktree("/w/api", 1)]);
        assert!(worktrees.are_listed(&session()));
        assert!(!worktrees.start_listing(&session()));
    }

    #[test]
    fn a_later_list_with_no_answer_keeps_the_older_changes() {
        let mut worktrees = LiveWorktrees::default();
        let mut web = worktree("/w/web", 1);
        web.read_at = "2026-12-21T12:06:00Z".to_string();
        worktrees.list(&session(), vec![worktree("/w/api", 1), web]);
        worktrees.cant_list(&session(), no_answer());
        assert!(worktrees.are_listed(&session()));
        let older = worktrees.older_changes(&session()).unwrap();
        assert_eq!(older.cant, no_answer());
        assert_eq!(older.read_at, "2026-12-21T12:06:00Z");
        assert!(!older.is_loading);

        assert!(worktrees.start_listing(&session()));
        assert!(!worktrees.start_listing(&session()));
        assert!(worktrees.older_changes(&session()).unwrap().is_loading);
        worktrees.change(worktree("/w/api", 2));
        assert_eq!(worktrees.older_changes(&session()), None);
    }

    #[test]
    fn a_failed_read_goes_away_with_the_next_good_one() {
        let mut worktrees = LiveWorktrees::default();
        worktrees.list(
            &session(),
            vec![worktree("/w/api", 1), worktree("/w/web", 1)],
        );
        worktrees.change(failing("/w/web", "github.com/acme/web"));
        let older = worktrees.older_changes(&session()).unwrap();
        assert_eq!(
            older.cant.why.repo(),
            Some(&RepoId("github.com/acme/web".to_string()))
        );
        worktrees.change(worktree("/w/api", 2));
        assert_eq!(worktrees.older_changes(&session()), Some(older));
        worktrees.change(worktree("/w/web", 1));
        assert_eq!(worktrees.older_changes(&session()), None);
    }

    #[test]
    fn an_older_change_is_dropped() {
        let mut worktrees = LiveWorktrees::default();
        worktrees.change(worktree("/w/api", 7));
        worktrees.change(worktree("/w/api", 6));
        assert_eq!(known(&worktrees), [("/w/api".to_string(), 7)]);
    }

    #[test]
    fn a_worktree_the_list_leaves_out_is_gone() {
        let mut worktrees = LiveWorktrees::default();
        worktrees.list(
            &session(),
            vec![worktree("/w/api", 1), worktree("/w/web", 1)],
        );
        worktrees.list(&session(), vec![worktree("/w/web", 1)]);
        assert_eq!(known(&worktrees), [("/w/web".to_string(), 1)]);
    }
}
