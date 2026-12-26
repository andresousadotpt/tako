use std::collections::HashMap;
use std::path::{Path, PathBuf};

use tako_protocol::git_host::{GitHostSetParams, HostType};
use tako_protocol::pull_request::{
    Draft, DraftChange, DraftRepo, PullRequestEnd, PullRequests, RepoProgress, SummaryCheck,
};
use tako_protocol::types::SessionId;

#[derive(Default)]
pub struct FakePullRequests {
    sessions: HashMap<SessionId, PullRequests>,
    ended_on_the_host: HashMap<PathBuf, PullRequestEnd>,
}

impl FakePullRequests {
    pub fn set(&mut self, state: PullRequests) {
        self.sessions.insert(state.session.clone(), state);
    }

    pub fn get(&mut self, session: &SessionId) -> PullRequests {
        self.of(session).clone()
    }

    pub fn end_on_the_host(&mut self, worktree: PathBuf, how: PullRequestEnd) {
        self.ended_on_the_host.insert(worktree, how);
    }

    pub fn check_ended(&mut self, session: &SessionId) -> PullRequests {
        let ended = self.ended_on_the_host.clone();
        let state = self.of(session);
        let before = state.draft.clone();
        for repo in &mut state.draft.repos {
            repo.ended = ended.get(&repo.worktree).copied().or(repo.ended);
        }
        if state.draft != before {
            state.draft.revision += 1;
        }
        state.clone()
    }

    pub fn edit(&mut self, session: &SessionId, change: &DraftChange) -> PullRequests {
        let state = self.of(session);
        take_back_a_repo(state, change);
        change_the_draft(&mut state.draft, change);
        state.draft.revision += 1;
        state.clone()
    }

    pub fn open(&mut self, session: &SessionId) -> PullRequests {
        let state = self.of(session);
        let has_one = |repo: &DraftRepo| state.pull_request_of(&repo.worktree).is_some();
        let included = || {
            let repos = state.draft.repos.iter().filter(|repo| repo.included);
            repos.filter(|repo| !repo.has_ended_with_nothing_new())
        };
        let runs_alone = included().all(|repo| has_one(repo) || repo.added_later);
        let has_work =
            |repo: &DraftRepo| !has_one(repo) || repo.has_new_work() || repo.failed.is_some();
        state.progress = included()
            .filter(|repo| !runs_alone || has_work(repo))
            .map(|repo| not_started(repo, has_one(repo)))
            .collect();
        state.sending = true;
        state.clone()
    }

    pub fn check_summary(&mut self, session: &SessionId) -> PullRequests {
        let state = self.of(session);
        state.check.is_running = true;
        state.check.has_failed = false;
        state.clone()
    }

    pub fn stop_check(&mut self, session: &SessionId) -> PullRequests {
        let state = self.of(session);
        state.check.is_running = false;
        state.clone()
    }

    pub fn set_host(&mut self, params: &GitHostSetParams) {
        for state in self.sessions.values_mut() {
            let mut repos = state.draft.repos.iter_mut();
            if let Some(repo) = repos.find(|repo| repo.worktree == params.folder) {
                repo.host_type = params.host_type;
                repo.included = params.host_type != Some(HostType::Other);
                state.draft.revision += 1;
            }
        }
    }

    pub fn settle(&mut self, session: &SessionId, worktree: &Path) -> PullRequests {
        let state = self.of(session);
        state
            .left_worktrees
            .retain(|left| left.worktree != worktree);
        state.clone()
    }

    fn of(&mut self, session: &SessionId) -> &mut PullRequests {
        self.sessions
            .entry(session.clone())
            .or_insert_with(|| PullRequests {
                session: session.clone(),
                draft: Draft::default(),
                check: SummaryCheck::default(),
                sending: false,
                progress: Vec::new(),
                pull_requests: Vec::new(),
                ended: Vec::new(),
                host_checks: Vec::new(),
                left_worktrees: Vec::new(),
                merged_with_no_pr: Vec::new(),
            })
    }
}

fn not_started(repo: &DraftRepo, had_a_pull_request: bool) -> RepoProgress {
    RepoProgress {
        worktree: repo.worktree.clone(),
        had_a_pull_request,
        had_ended: repo.ended.is_some(),
        added_later: repo.added_later && !had_a_pull_request,
        doing: None,
        done: None,
    }
}

fn take_back_a_repo(state: &mut PullRequests, change: &DraftChange) {
    let DraftChange::Include { worktree, included } = change else {
        return;
    };
    let others_are_open =
        !state.pull_requests.is_empty() && state.pull_request_of(worktree).is_none();
    let mut repos = state.draft.repos.iter_mut();
    if let Some(repo) = repos.find(|repo| repo.worktree == *worktree) {
        let was_left_out = !repo.included;
        repo.added_later = *included && (repo.added_later || (was_left_out && others_are_open));
    }
}

fn change_the_draft(draft: &mut Draft, change: &DraftChange) {
    match change {
        DraftChange::Summary { text } => draft.summary.clone_from(text),
        DraftChange::Order { worktrees } => {
            draft.repos.sort_by_key(|repo| {
                let mut places = worktrees.iter();
                places
                    .position(|worktree| *worktree == repo.worktree)
                    .unwrap_or(worktrees.len())
            });
            draft.order_reason = None;
        }
        DraftChange::Title { worktree, title } => {
            for repo in draft.repos.iter_mut().filter(|r| r.worktree == *worktree) {
                repo.title.clone_from(title);
            }
        }
        DraftChange::CommitMessage { worktree, text } => {
            for repo in draft.repos.iter_mut().filter(|r| r.worktree == *worktree) {
                repo.commit_message.clone_from(text);
            }
        }
        DraftChange::Include { worktree, included } => {
            for repo in draft.repos.iter_mut().filter(|r| r.worktree == *worktree) {
                repo.included = *included;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample_pull_requests;

    fn sample() -> (FakePullRequests, SessionId, Vec<PathBuf>) {
        let state = sample_pull_requests("retry", |repo| PathBuf::from("/worktrees").join(repo));
        let worktrees = state.draft.repos.iter().map(|r| r.worktree.clone());
        let worktrees = worktrees.collect();
        let mut fake = FakePullRequests::default();
        fake.set(state);
        (fake, SessionId("retry".to_string()), worktrees)
    }

    #[test]
    fn a_session_you_never_set_has_no_repos() {
        let mut fake = FakePullRequests::default();
        let state = fake.get(&SessionId("api".to_string()));
        assert!(state.draft.repos.is_empty() && !state.sending);
    }

    #[test]
    fn an_edit_changes_the_draft_and_its_revision() {
        let (mut fake, session, worktrees) = sample();
        let before = fake.get(&session).draft.revision;
        let uncheck = DraftChange::Include {
            worktree: worktrees[0].clone(),
            included: false,
        };
        let after = fake.edit(&session, &uncheck).draft;
        assert!(!after.repos[0].included && after.repos[1].included);
        assert!(after.revision > before);
    }

    #[test]
    fn opening_starts_the_included_repos() {
        let (mut fake, session, worktrees) = sample();
        let uncheck = DraftChange::Include {
            worktree: worktrees[0].clone(),
            included: false,
        };
        fake.edit(&session, &uncheck);
        let state = fake.open(&session);
        assert!(state.sending);
        assert_eq!(state.progress.len(), 2);
    }
}
