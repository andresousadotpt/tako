use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use tako_protocol::RpcError;
use tako_protocol::bot::{PullRequestChange, PullRequestHead, StartedBy};

use crate::bots::found::Found;
use crate::bots::run::folder_of;
use crate::daemon::Daemon;
use crate::definitions::bot::Bot;
use crate::git_host_methods::in_background;
use crate::git_hosts::{
    Check, CheckState, HostRepo, PullRequest, PullRequestId, PullRequestState, YourPullRequest,
};
use crate::pull_requests::ended;
use crate::repo_folder::RepoFolder;
use crate::timer::{Look, Seen};
use crate::worktrees::BRANCH_PREFIX;

const NO_REPO: &str =
    "A bot that watches your pull requests needs a repo. Add it to repos in the bot's file.";
const SHOWN_COMMIT: usize = 7;

type Looks = BTreeMap<String, Look>;

struct Listed {
    repo: HostRepo,
    open: Vec<YourPullRequest>,
    over: Vec<PullRequest>,
}

pub async fn look(
    daemon: &Arc<Daemon>,
    found: &Found,
    bot: &Bot,
    key: &str,
) -> Result<Option<StartedBy>, String> {
    let said = |error: RpcError| error.message;
    let folder = folder_of(daemon, found, bot).await.map_err(said)?;
    let folder = RepoFolder::open(Arc::clone(daemon), folder.ok_or(NO_REPO)?).await;
    let before = match daemon.timer().seen(key) {
        Some(Seen::PullRequests(looks)) => Some(looks),
        _ => None,
    };
    let known = before.clone().unwrap_or_default();
    let listed = in_background(move || list(&folder, &known)).await;
    let Listed { repo, open, over } = listed.map_err(said)?;
    let own = format!("{BRANCH_PREFIX}/{}/", bot.name);
    let open: Vec<YourPullRequest> = open
        .into_iter()
        .filter(|one| !one.branch.starts_with(&own))
        .collect();
    let (after, changes) = compare(before.as_ref(), &repo, &open, &over);
    daemon.timer().sees(key, Seen::PullRequests(after));
    Ok((!changes.is_empty()).then_some(StartedBy::PullRequests { changes }))
}

fn list(folder: &RepoFolder, known: &Looks) -> Result<Listed, RpcError> {
    let (repo, driver) = folder.host_to_read()?;
    let open = driver.your_open_ones(&repo).map_err(|error| {
        let problem = folder.ready_host().err();
        problem.unwrap_or_else(|| RpcError::internal(error.to_string()))
    })?;
    let is_listed = |url: &String| open.iter().any(|one| one.url == *url);
    let over = known
        .keys()
        .filter(|url| !is_listed(url))
        .filter_map(|url| PullRequestId::from_url(url))
        .filter(|id| id.repo.is_same(&repo))
        .filter_map(|id| ended::read(driver.as_ref(), &id).ok()?)
        .filter(|one| one.state != PullRequestState::Open)
        .collect();
    Ok(Listed { repo, open, over })
}

fn compare(
    before: Option<&Looks>,
    repo: &HostRepo,
    open: &[YourPullRequest],
    over: &[PullRequest],
) -> (Looks, Vec<PullRequestChange>) {
    let known = before.cloned().unwrap_or_default();
    let mut changes = Vec::new();
    for one in over.iter().filter(|one| known.contains_key(&one.url)) {
        let how = match one.state {
            PullRequestState::Merged => "It's merged.",
            _ => "It's closed, and not merged.",
        };
        changes.push(PullRequestChange {
            url: one.url.clone(),
            title: one.title.clone(),
            number: one.id.number,
            head: None,
            what: vec![how.to_string()],
        });
    }
    for one in open {
        let Some(before) = known.get(&one.url) else {
            continue;
        };
        let what = what_changed(before, one);
        if !what.is_empty() {
            changes.push(PullRequestChange {
                url: one.url.clone(),
                title: one.title.clone(),
                number: one.id.number,
                head: Some(PullRequestHead {
                    branch: one.branch.clone(),
                    commit: one.commit.clone(),
                }),
                what,
            });
        }
    }
    let is_of_the_repo =
        |url: &str| PullRequestId::from_url(url).is_some_and(|id| id.repo.is_same(repo));
    let mut after: Looks = known
        .into_iter()
        .filter(|(url, _)| is_of_the_repo(url))
        .filter(|(url, _)| !over.iter().any(|one| one.url == *url))
        .collect();
    after.extend(open.iter().map(|one| (one.url.clone(), look_of(one))));
    (after, changes)
}

fn look_of(one: &YourPullRequest) -> Look {
    let is_done = |check: &Check| check.state != CheckState::Pending;
    Look {
        commit: one.commit.clone(),
        failed: failed(one).map(|check| check.name.clone()).collect(),
        checks_done: !one.checks.is_empty() && one.checks.iter().all(is_done),
        reviews: one.reviews,
        comments: one.comments,
    }
}

fn failed(one: &YourPullRequest) -> impl Iterator<Item = &Check> {
    let is_failed = |check: &&Check| check.state == CheckState::Failed;
    one.checks.iter().filter(is_failed)
}

fn what_changed(before: &Look, one: &YourPullRequest) -> Vec<String> {
    let now = look_of(one);
    let has_new_commits = now.commit != before.commit;
    let (failed_before, done_before) = if has_new_commits {
        (BTreeSet::new(), false)
    } else {
        (before.failed.clone(), before.checks_done)
    };
    let newly_failed = failed(one).filter(|check| !failed_before.contains(&check.name));
    let commit: String = now.commit.chars().take(SHOWN_COMMIT).collect();
    let mut what: Vec<String> = Vec::new();
    if has_new_commits {
        what.push(format!("It has new commits. The newest is {commit}."));
    }
    what.extend(newly_failed.map(|check| match &check.url {
        Some(url) => format!("A check failed: {}, {url}", check.name),
        None => format!("A check failed: {}", check.name),
    }));
    if now.checks_done && !done_before {
        what.push(if now.failed.is_empty() {
            "Its checks are done, and none failed.".to_string()
        } else {
            format!("Its checks are done. {} failed.", now.failed.len())
        });
    }
    what.extend(more(now.reviews, before.reviews, "review"));
    what.extend(more(now.comments, before.comments, "comment"));
    what
}

fn more(now: usize, before: usize, name: &str) -> Option<String> {
    match now.saturating_sub(before) {
        0 => None,
        1 => Some(format!("It has 1 new {name}.")),
        new => Some(format!("It has {new} new {name}s.")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git_hosts::HostText;

    const URL: &str = "https://github.com/acme/api/pull/12";

    fn repo() -> HostRepo {
        HostRepo::new("github.com", "acme/api").unwrap()
    }

    fn check(name: &str, state: CheckState) -> Check {
        Check {
            name: name.to_string(),
            state,
            url: None,
        }
    }

    fn open(commit: &str, checks: Vec<Check>) -> YourPullRequest {
        YourPullRequest {
            id: PullRequestId {
                repo: repo(),
                number: 12,
            },
            url: URL.to_string(),
            title: "Retry failed uploads".to_string(),
            branch: "retry".to_string(),
            commit: commit.to_string(),
            checks,
            reviews: 0,
            comments: 1,
        }
    }

    fn what(before: &YourPullRequest, now: &YourPullRequest) -> Vec<String> {
        what_changed(&look_of(before), now)
    }

    #[test]
    fn the_first_look_and_a_new_pull_request_start_nothing() {
        let one = open("aaa", vec![check("lint", CheckState::Failed)]);
        let (after, changes) = compare(None, &repo(), std::slice::from_ref(&one), &[]);
        assert!(changes.is_empty());
        assert!(after.contains_key(URL));
        let (_, changes) = compare(Some(&Looks::new()), &repo(), &[one], &[]);
        assert!(changes.is_empty());
    }

    #[test]
    fn a_failed_check_counts_at_once_and_the_others_when_all_are_done() {
        let (lint, test) = ("lint", "test");
        let pending = CheckState::Pending;
        let start = open("aaa", vec![check(lint, pending), check(test, pending)]);
        let passed = vec![check(lint, CheckState::Passed), check(test, pending)];
        assert!(what(&start, &open("aaa", passed.clone())).is_empty());
        let failed = vec![check(lint, CheckState::Failed), check(test, pending)];
        let failed = open("aaa", failed);
        assert_eq!(what(&start, &failed), ["A check failed: lint"]);
        assert!(what(&failed, &failed).is_empty());
        let all = [CheckState::Failed, CheckState::Passed];
        let done = open("aaa", vec![check(lint, all[0]), check(test, all[1])]);
        assert_eq!(what(&failed, &done), ["Its checks are done. 1 failed."]);
        let passed = open("aaa", vec![check(lint, CheckState::Passed)]);
        assert_eq!(
            what(&start, &passed),
            ["Its checks are done, and none failed."]
        );
    }

    #[test]
    fn new_commits_start_the_checks_again() {
        let failed = vec![check("lint", CheckState::Failed)];
        let before = open("aaaaaaaaa", failed.clone());
        let now = open("bbbbbbbbb", failed);
        assert_eq!(
            what(&before, &now),
            [
                "It has new commits. The newest is bbbbbbb.",
                "A check failed: lint",
                "Its checks are done. 1 failed."
            ]
        );
    }

    #[test]
    fn new_reviews_and_comments_count_and_deleted_ones_dont() {
        let before = open("aaa", Vec::new());
        let now = YourPullRequest {
            reviews: 1,
            comments: 3,
            ..before.clone()
        };
        assert_eq!(
            what(&before, &now),
            ["It has 1 new review.", "It has 2 new comments."]
        );
        assert!(what(&now, &before).is_empty());
    }

    #[test]
    fn a_merge_counts_once() {
        let one = open("aaa", Vec::new());
        let before = Looks::from([(one.url.clone(), look_of(&one))]);
        let merged = PullRequest {
            id: one.id.clone(),
            url: one.url.clone(),
            title: one.title.clone(),
            body: HostText::new("", &[]),
            state: PullRequestState::Merged,
            ended_at: None,
            draft: false,
            author: None,
            base: "main".to_string(),
            base_commit: None,
            branch: one.branch.clone(),
            commit: one.commit.clone(),
        };
        let (after, changes) = compare(Some(&before), &repo(), &[], &[merged]);
        assert!(after.is_empty());
        assert_eq!(changes[0].what, ["It's merged."]);
        assert_eq!(changes[0].head, None);
    }

    #[test]
    fn one_that_didnt_answer_stays_and_one_of_another_repo_goes() {
        let one = open("aaa", Vec::new());
        let elsewhere = "https://github.com/acme/web/pull/3".to_string();
        let before = Looks::from([(one.url.clone(), look_of(&one)), (elsewhere, look_of(&one))]);
        let (after, changes) = compare(Some(&before), &repo(), &[], &[]);
        assert!(changes.is_empty());
        assert_eq!(after.keys().collect::<Vec<_>>(), [URL]);
    }
}
