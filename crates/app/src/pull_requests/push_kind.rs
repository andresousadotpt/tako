use tako_protocol::pull_request::{Draft, DraftRepo, PullRequestEnd, PullRequests, RepoProgress};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PushKind {
    OpensPrs,
    SendsChanges,
}

impl PushKind {
    pub fn of_the_run(latest: &PullRequests) -> PushKind {
        let mut progress = latest.progress.iter();
        let is_later_work = |repo: &RepoProgress| repo.had_a_pull_request || repo.added_later;
        if !latest.progress.is_empty() && progress.all(is_later_work) {
            PushKind::SendsChanges
        } else {
            PushKind::OpensPrs
        }
    }

    pub fn of_the_next(latest: &PullRequests, draft: &Draft) -> PushKind {
        let is_later_work = |repo: &DraftRepo| has_one(latest, repo) || repo.added_later;
        let mut included = draft.repos.iter().filter(|repo| repo.included);
        if !latest.pull_requests.is_empty() && included.all(is_later_work) {
            PushKind::SendsChanges
        } else {
            PushKind::OpensPrs
        }
    }

    pub fn repos_in<'a>(self, latest: &PullRequests, draft: &'a Draft) -> Vec<&'a DraftRepo> {
        let repos = draft.repos.iter();
        match self {
            PushKind::OpensPrs => repos
                .filter(|repo| !repo.has_ended_with_nothing_new())
                .collect(),
            PushKind::SendsChanges => repos
                .filter(|repo| {
                    has_new_work(latest, repo)
                        || is_left_out(latest, repo)
                        || (repo.added_later && !has_one(latest, repo))
                })
                .collect(),
        }
    }
}

fn has_one(latest: &PullRequests, repo: &DraftRepo) -> bool {
    latest.pull_request_of(&repo.worktree).is_some()
}

fn has_new_work(latest: &PullRequests, repo: &DraftRepo) -> bool {
    has_one(latest, repo) && repo.has_new_work()
}

fn is_left_out(latest: &PullRequests, repo: &DraftRepo) -> bool {
    !has_one(latest, repo) && repo.can_open_a_pull_request()
}

pub fn a_pr_has_new_work(latest: &PullRequests) -> bool {
    let mut repos = latest.draft.repos.iter();
    repos.any(|repo| has_new_work(latest, repo))
}

pub fn left_out<'a>(latest: &PullRequests, draft: &'a Draft) -> Vec<&'a DraftRepo> {
    let repos = draft.repos.iter();
    repos.filter(|repo| is_left_out(latest, repo)).collect()
}

pub fn opens_a_new_pr(latest: &PullRequests, repo: &DraftRepo) -> bool {
    repo.ended.is_some() || !has_one(latest, repo)
}

pub fn repos_to_push<'a>(latest: &PullRequests, draft: &'a Draft) -> Vec<&'a DraftRepo> {
    let mut repos = PushKind::of_the_next(latest, draft).repos_in(latest, draft);
    repos.retain(|repo| repo.included);
    repos
}

pub fn new_prs_in_the_run(latest: &PullRequests) -> usize {
    let progress = latest.progress.iter();
    progress.filter(|repo| repo.opens_a_pull_request()).count()
}

pub fn a_pr_can_change_on_the_host(latest: &PullRequests, draft: &Draft) -> bool {
    let to_push = repos_to_push(latest, draft);
    let can_change =
        |repo: &&DraftRepo| has_one(latest, repo) && repo.ended != Some(PullRequestEnd::Merged);
    to_push.iter().any(can_change)
}
