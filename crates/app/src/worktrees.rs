use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use tako_protocol::types::SessionId;
use tako_protocol::worktree::Worktree;

#[derive(Debug, Default)]
pub struct LiveWorktrees {
    sessions: BTreeMap<SessionId, BTreeMap<PathBuf, Worktree>>,
    listed: BTreeSet<SessionId>,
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
        self.listed.clear();
    }

    pub fn are_listed(&self, session: &SessionId) -> bool {
        self.listed.contains(session)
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
        self.listed.insert(session.clone());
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
