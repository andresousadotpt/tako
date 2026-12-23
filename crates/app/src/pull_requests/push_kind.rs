use tako_protocol::pull_request::{Draft, DraftRepo, PullRequests};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PushKind {
    OpensPrs,
    SendsChanges,
}

impl PushKind {
    pub fn of_the_run(latest: &PullRequests) -> PushKind {
        let mut progress = latest.progress.iter();
        if !latest.progress.is_empty() && progress.all(|repo| repo.had_a_pull_request) {
            PushKind::SendsChanges
        } else {
            PushKind::OpensPrs
        }
    }

    pub fn of_the_next(latest: &PullRequests, draft: &Draft) -> PushKind {
        let has_one = |repo: &DraftRepo| latest.pull_request_of(&repo.worktree).is_some();
        let mut included = draft.repos.iter().filter(|repo| repo.included);
        if !latest.pull_requests.is_empty() && included.all(has_one) {
            PushKind::SendsChanges
        } else {
            PushKind::OpensPrs
        }
    }
}

pub fn with_new_work<'a>(latest: &PullRequests, draft: &'a Draft) -> Vec<&'a DraftRepo> {
    let has_one = |repo: &DraftRepo| latest.pull_request_of(&repo.worktree).is_some();
    let repos = draft.repos.iter();
    repos
        .filter(|repo| has_one(repo) && repo.has_new_work())
        .collect()
}

impl PushKind {
    pub fn repos_in<'a>(self, latest: &PullRequests, draft: &'a Draft) -> Vec<&'a DraftRepo> {
        match self {
            PushKind::OpensPrs => draft.repos.iter().collect(),
            PushKind::SendsChanges => with_new_work(latest, draft),
        }
    }
}

pub fn repos_to_push<'a>(latest: &PullRequests, draft: &'a Draft) -> Vec<&'a DraftRepo> {
    let mut repos = PushKind::of_the_next(latest, draft).repos_in(latest, draft);
    repos.retain(|repo| repo.included);
    repos
}
