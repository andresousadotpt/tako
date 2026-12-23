use std::path::Path;

use tako_protocol::pull_request::{
    DraftRepo, OpenedPullRequest, PullRequests, RepoProgress, SendStep,
};
use tako_protocol::storage::RepoId;

use crate::labels::push;
use crate::labels::task::NameOfRepo;
use crate::pull_requests::card::{Block, RepoMark, RepoRow, RepoState, Told, ToldTone};
use crate::pull_requests::push_kind::{PushKind, new_prs_in_the_run};

pub fn running(latest: &PullRequests, name_of: NameOfRepo) -> Told {
    let count = latest.progress.len();
    let step = step_now(latest);
    let pushes_come_first = matches!(step, SendStep::Commit | SendStep::Push);
    let no_pr_opens_yet = || pushes_come_first.then(|| push::no_pr_opens_until(count));
    let new_prs = new_prs_in_the_run(latest);
    let (title, step, note) = match PushKind::of_the_run(latest) {
        PushKind::OpensPrs => (push::opening(count), step, no_pr_opens_yet()),
        PushKind::SendsChanges if new_prs > 0 => (push::opening(new_prs), step, no_pr_opens_yet()),
        PushKind::SendsChanges => (
            push::pushing_changes(count),
            if pushes_come_first {
                step
            } else {
                SendStep::Push
            },
            Some(push::EACH_PR_GETS_THE_WORK.to_string()),
        ),
    };
    Told {
        tone: ToldTone::Working,
        title,
        blocks: vec![Block::Repos(running_rows(latest, step, name_of))],
        notes: note.into_iter().collect(),
        buttons: Vec::new(),
        link: None,
    }
}

fn next_step(done: Option<SendStep>) -> SendStep {
    match done {
        None => SendStep::Commit,
        Some(SendStep::Commit) => SendStep::Push,
        Some(SendStep::Push) => SendStep::Open,
        Some(SendStep::Open | SendStep::Link) => SendStep::Link,
    }
}

fn place(step: Option<SendStep>) -> usize {
    match step {
        None => 0,
        Some(SendStep::Commit) => 1,
        Some(SendStep::Push) => 2,
        Some(SendStep::Open) => 3,
        Some(SendStep::Link) => 4,
    }
}

fn step_now(latest: &PullRequests) -> SendStep {
    let doing = latest.progress.iter().find_map(|repo| repo.doing);
    let least_done = latest
        .progress
        .iter()
        .map(|repo| repo.done)
        .min_by_key(|done| place(*done));
    doing.unwrap_or_else(|| next_step(least_done.flatten()))
}

fn running_rows(latest: &PullRequests, step: SendStep, name_of: NameOfRepo) -> Vec<RepoRow> {
    let is_done = |repo: &RepoProgress| place(repo.done) >= place(Some(step));
    let working = latest
        .progress
        .iter()
        .find(|repo| repo.doing.is_some() && !is_done(repo))
        .or_else(|| latest.progress.iter().find(|repo| !is_done(repo)));
    latest
        .progress
        .iter()
        .filter_map(|repo| {
            let id = repo_of(latest, &repo.worktree)?;
            let is_working = working.is_some_and(|working| working.worktree == repo.worktree);
            let (mark, state) = if is_working {
                let said = RepoState::Said(push::doing(step).to_string());
                (RepoMark::Working, said)
            } else if is_done(repo) {
                (RepoMark::Done, what_is_done(repo, latest))
            } else {
                let before = working.and_then(|working| repo_of(latest, &working.worktree));
                let name = before.map(|repo| name_of(&repo)).unwrap_or_default();
                (RepoMark::Waits, RepoState::Said(push::waits_for(&name)))
            };
            Some(RepoRow {
                repo: id,
                mark,
                state,
            })
        })
        .collect()
}

fn what_is_done(repo: &RepoProgress, latest: &PullRequests) -> RepoState {
    match latest.pull_request_of(&repo.worktree) {
        Some(opened)
            if repo.opens_a_pull_request() && place(repo.done) >= place(Some(SendStep::Open)) =>
        {
            is_open(opened)
        }
        _ if place(repo.done) >= place(Some(SendStep::Push)) => {
            RepoState::Said(push::PUSHED.to_string())
        }
        _ => RepoState::Said(push::COMMITTED.to_string()),
    }
}

pub fn is_open(opened: &OpenedPullRequest) -> RepoState {
    RepoState::Opened {
        number: opened.number,
        url: opened.url.clone(),
    }
}

fn repo_of(latest: &PullRequests, worktree: &Path) -> Option<RepoId> {
    let drafted = latest.draft.repos.iter();
    drafted
        .filter(|repo| repo.worktree == worktree)
        .map(|repo| repo.repo.clone())
        .chain(
            latest
                .pull_request_of(worktree)
                .map(|opened| opened.repo.clone()),
        )
        .next()
}

pub struct SoFar<'a> {
    pub latest: &'a PullRequests,
    pub kind: PushKind,
}

impl<'a> SoFar<'a> {
    pub fn of_the_run(latest: &'a PullRequests) -> SoFar<'a> {
        let kind = PushKind::of_the_run(latest);
        SoFar { latest, kind }
    }

    pub fn of_the_next(latest: &'a PullRequests) -> SoFar<'a> {
        let kind = PushKind::of_the_next(latest, &latest.draft);
        SoFar { latest, kind }
    }

    pub fn is_pushed(&self, repo: &DraftRepo) -> bool {
        repo.is_pushed || self.has_done(repo, SendStep::Push)
    }

    pub fn is_committed(&self, repo: &DraftRepo) -> bool {
        self.has_done(repo, SendStep::Commit)
    }

    fn has_done(&self, repo: &DraftRepo, step: SendStep) -> bool {
        let mut progress = self.latest.progress.iter();
        progress
            .any(|known| known.worktree == repo.worktree && place(known.done) >= place(Some(step)))
    }

    pub fn nothing_is_pushed(&self) -> bool {
        if self.kind == PushKind::SendsChanges {
            return !self.stopped_after_a_push();
        }
        let mut repos = self.latest.draft.repos.iter();
        !repos.any(|repo| self.is_pushed(repo)) && self.no_pr_opened()
    }

    pub fn nothing_was_pushed(&self) -> Option<&'static str> {
        match (self.nothing_is_pushed(), self.kind) {
            (true, PushKind::SendsChanges) => Some("Nothing was pushed."),
            (true, PushKind::OpensPrs) => Some("Nothing was pushed, and no PR opened."),
            (false, _) => self.no_pr_opened().then_some("No PR opened."),
        }
    }

    fn stopped_after_a_push(&self) -> bool {
        let mut repos = self.latest.draft.repos.iter();
        let mut progress = self.latest.progress.iter();
        repos.any(|repo| repo.failed.is_some())
            && progress.any(|repo| place(repo.done) >= place(Some(SendStep::Push)))
    }

    pub fn no_pr_opened(&self) -> bool {
        self.latest.pull_requests.is_empty()
    }

    pub fn included(&self) -> impl Iterator<Item = &'a DraftRepo> {
        let latest = self.latest;
        let kind = self.kind;
        let is_in_the_run = move |repo: &DraftRepo| {
            let mut progress = latest.progress.iter();
            progress.any(|known| known.worktree == repo.worktree)
        };
        latest.draft.repos.iter().filter(move |repo| {
            repo.included && (kind == PushKind::OpensPrs || is_in_the_run(repo))
        })
    }
}
