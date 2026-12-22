mod listing;

use std::collections::BTreeMap;
use std::path::PathBuf;

use tako_protocol::types::SessionId;
use tako_protocol::worktree::Worktree;

pub use self::listing::{CantList, Listing, WhyNot};

#[derive(Debug, Default)]
pub struct LiveWorktrees {
    sessions: BTreeMap<SessionId, BTreeMap<PathBuf, Worktree>>,
    listings: BTreeMap<SessionId, Listing>,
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
    }

    pub fn listing(&self, session: &SessionId) -> Option<&Listing> {
        self.listings.get(session)
    }

    pub fn are_listed(&self, session: &SessionId) -> bool {
        self.listing(session) == Some(&Listing::Listed)
    }

    pub fn start_listing(&mut self, session: &SessionId) -> bool {
        match self.listings.get_mut(session) {
            Some(listing @ Listing::Failed(_)) => {
                *listing = Listing::TryingAgain;
                true
            }
            Some(Listing::Listed | Listing::TryingAgain) | None => false,
        }
    }

    pub fn cant_list(&mut self, session: &SessionId, cant: CantList) {
        self.listings.insert(session.clone(), Listing::Failed(cant));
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
    }

    pub fn change(&mut self, worktree: Worktree) {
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
    use tako_protocol::worktree::Watching;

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
            branch: "tako/api/writer".to_string(),
            base: "a".to_string(),
            head: "b".to_string(),
            files: Vec::new(),
            more_files: 0,
            revision,
            watching: Watching::Events,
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

    #[test]
    fn a_list_that_failed_waits_until_you_try_again() {
        let mut worktrees = LiveWorktrees::default();
        assert!(!worktrees.start_listing(&session()));
        assert_eq!(worktrees.listing(&session()), None);
        worktrees.list(&session(), vec![worktree("/w/api", 1)]);
        assert!(!worktrees.start_listing(&session()));

        let cant = CantList {
            why: WhyNot::NoAnswer,
            at: Timestamp::UNIX_EPOCH,
        };
        worktrees.cant_list(&session(), cant.clone());
        assert!(!worktrees.are_listed(&session()));
        assert_eq!(worktrees.listing(&session()), Some(&Listing::Failed(cant)));

        assert!(worktrees.start_listing(&session()));
        assert!(!worktrees.start_listing(&session()));
        assert_eq!(worktrees.listing(&session()), Some(&Listing::TryingAgain));
        worktrees.list(&session(), vec![worktree("/w/api", 1)]);
        assert!(worktrees.are_listed(&session()));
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
