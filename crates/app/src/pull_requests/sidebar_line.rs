use jiff::Timestamp;
use jiff::tz::TimeZone;
use tako_protocol::pull_request::{
    Draft, FailedStep, FailedStepReason, OpenedPullRequest, PullRequestEnd, PullRequests, SendStep,
};
use tako_protocol::session::SessionInfo;
use tako_protocol::types::PullRequestsEnded;
use tako_protocol::worktree::Worktree;

use crate::labels::{changed_lines, how_long_ago, push};
use crate::pull_requests::card::Stage;
use crate::pull_requests::flow::{PushFlow, Refusal};
use crate::pull_requests::push_kind::{
    PushKind, a_pr_has_new_work, new_prs_in_the_run, repos_to_push,
};
use crate::pull_requests::{Offer, is_at_rest, what_you_can_push};
use crate::session_status::{StatusLine, Tone};

pub fn of_the_card(flow: &PushFlow) -> Option<StatusLine> {
    let (tone, text) = match Stage::of(flow)? {
        Stage::Running(latest) => {
            let text = match (PushKind::of_the_run(latest), new_prs_in_the_run(latest)) {
                (PushKind::OpensPrs, _) => push::opening(latest.progress.len()),
                (PushKind::SendsChanges, 0) => push::PUSHING_CHANGES.to_string(),
                (PushKind::SendsChanges, new_prs) => push::opening(new_prs),
            };
            (Tone::Quiet, text)
        }
        Stage::Refused(Refusal::Secrets(secrets)) => {
            (Tone::Working, push::possible_secrets(secrets.count()))
        }
        Stage::Refused(_) => return None,
        Stage::Review(looked_at) => {
            let draft = flow.draft()?;
            let latest = flow.latest()?;
            let text = match PushKind::of_the_next(latest, looked_at) {
                PushKind::OpensPrs => push::to_approve(included(&draft)),
                PushKind::SendsChanges if !a_pr_has_new_work(latest) => {
                    push::to_approve(repos_to_push(latest, &draft).len())
                }
                PushKind::SendsChanges => push::CHANGES_TO_PUSH.to_string(),
            };
            (Tone::Working, text)
        }
        Stage::Failed(_, failed) => what_failed(flow, failed)?,
    };
    Some(StatusLine { tone, text })
}

pub fn at_rest<'a>(
    flow: &PushFlow,
    info: &SessionInfo,
    worktrees: impl Iterator<Item = &'a Worktree>,
) -> Option<StatusLine> {
    let (tone, text) = match what_you_can_push(flow, info) {
        Some(Offer::OpenPrs) if flow.draft()?.has_no_summary() => {
            (Tone::Working, push::SUMMARY_TO_WRITE.to_string())
        }
        Some(Offer::OpenPrs) => return None,
        Some(Offer::PushChanges) => (Tone::Working, push::CHANGES_TO_PUSH.to_string()),
        Some(Offer::OpenMorePrs(_)) | None => {
            let latest = flow.latest().filter(|_| is_at_rest(info))?;
            let sends_changes =
                PushKind::of_the_next(latest, &latest.draft) == PushKind::SendsChanges;
            if !sends_changes || !has_an_open_pr(latest) {
                return None;
            }
            (
                Tone::Ready,
                push::pr_ready(&lines_in_the_prs(latest, worktrees)),
            )
        }
    };
    Some(StatusLine { tone, text })
}

pub fn all_ended(ended: &PullRequestsEnded, now: Timestamp, zone: &TimeZone) -> StatusLine {
    let when = || {
        let at = ended.at.as_deref()?.parse().ok()?;
        Some(how_long_ago(at, now, zone))
    };
    StatusLine {
        tone: Tone::Past,
        text: match ended.how {
            PullRequestEnd::Merged => push::merged(when().as_deref()),
            PullRequestEnd::Closed => push::PR_CLOSED.to_string(),
        },
    }
}

fn lines_in_the_prs<'a>(
    latest: &PullRequests,
    worktrees: impl Iterator<Item = &'a Worktree>,
) -> String {
    let files = worktrees
        .filter(|worktree| latest.pull_request_of(&worktree.worktree).is_some())
        .flat_map(|worktree| &worktree.files);
    let (added, removed) = files.fold((0, 0), |(added, removed), file| {
        (added + file.added as usize, removed + file.removed as usize)
    });
    changed_lines(added, removed)
}

fn has_an_open_pr(latest: &PullRequests) -> bool {
    let has_ended = |opened: &OpenedPullRequest| {
        let mut repos = latest.draft.repos.iter();
        let mut ended = latest.ended.iter();
        ended.any(|ended| ended.url == opened.url)
            || repos.any(|repo| repo.worktree == opened.worktree && repo.ended.is_some())
    };
    latest.pull_requests.iter().any(|opened| !has_ended(opened))
}

fn included(draft: &Draft) -> usize {
    draft.repos.iter().filter(|repo| repo.included).count()
}

fn what_failed(flow: &PushFlow, failed: &FailedStep) -> Option<(Tone, String)> {
    let latest = flow.latest()?;
    Some(match (failed.reason, failed.step) {
        (FailedStepReason::Secret, _) => {
            let count = failed.secrets.len() + failed.more_secrets as usize;
            (Tone::Working, push::possible_secrets(count))
        }
        (FailedStepReason::Changed, _) => {
            (Tone::Failed, push::CHANGED_SINCE_YOU_LOOKED.to_string())
        }
        (FailedStepReason::Merged, _) => (Tone::Failed, push::PR_MERGED.to_string()),
        (FailedStepReason::Closed, _) => (Tone::Failed, push::PR_CLOSED.to_string()),
        (FailedStepReason::Rejected, _) => (Tone::Failed, push::PUSH_REJECTED.to_string()),
        (FailedStepReason::Command, SendStep::Commit) => {
            (Tone::Failed, push::COMMIT_FAILED.to_string())
        }
        (FailedStepReason::Command, SendStep::Push) => {
            (Tone::Failed, push::PUSH_FAILED.to_string())
        }
        (FailedStepReason::Command, SendStep::Open) => {
            let has_no_open_pr = |opened: &OpenedPullRequest| {
                let mut repos = latest.draft.repos.iter();
                repos.any(|repo| {
                    repo.worktree == opened.worktree
                        && (repo.failed.is_some() || repo.ended.is_some())
                })
            };
            let opened = latest.pull_requests.iter();
            let open = opened.filter(|opened| !has_no_open_pr(opened)).count();
            let count = included(&latest.draft);
            (Tone::Failed, push::some_are_open(open, count))
        }
        (FailedStepReason::Command, SendStep::Link) => {
            (Tone::Asking, push::LINKS_MISSING.to_string())
        }
    })
}
