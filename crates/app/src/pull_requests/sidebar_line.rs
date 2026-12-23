use tako_protocol::pull_request::{Draft, FailedStep, FailedStepReason, SendStep};
use tako_protocol::session::SessionInfo;

use crate::labels::push;
use crate::pull_requests::card::Stage;
use crate::pull_requests::flow::{PushFlow, Refusal};
use crate::pull_requests::has_changes_to_open;
use crate::session_status::{StatusLine, Tone};

pub fn of_the_card(flow: &PushFlow) -> Option<StatusLine> {
    let (tone, text) = match Stage::of(flow)? {
        Stage::Running(latest) => (Tone::Quiet, push::opening(latest.progress.len())),
        Stage::Refused(Refusal::Secrets(secrets)) => {
            (Tone::Working, push::possible_secrets(secrets.count()))
        }
        Stage::Refused(_) => return None,
        Stage::Review(_) => {
            let draft = flow.draft()?;
            (Tone::Working, push::to_approve(included(&draft)))
        }
        Stage::Failed(_, failed) => what_failed(flow, failed)?,
    };
    Some(StatusLine { tone, text })
}

pub fn of_the_summary(flow: &PushFlow, info: &SessionInfo) -> Option<StatusLine> {
    let has_no_summary = flow.draft()?.has_no_summary();
    (has_no_summary && has_changes_to_open(flow, info)).then(|| StatusLine {
        tone: Tone::Working,
        text: push::SUMMARY_TO_WRITE.to_string(),
    })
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
        (FailedStepReason::Rejected, _) => (Tone::Failed, push::PUSH_REJECTED.to_string()),
        (FailedStepReason::Command, SendStep::Commit) => {
            (Tone::Failed, push::COMMIT_FAILED.to_string())
        }
        (FailedStepReason::Command, SendStep::Push) => {
            (Tone::Failed, push::PUSH_FAILED.to_string())
        }
        (FailedStepReason::Command, SendStep::Open) => {
            let open = latest.pull_requests.len();
            let count = included(&latest.draft);
            (Tone::Failed, push::some_are_open(open, count))
        }
        (FailedStepReason::Command, SendStep::Link) => {
            (Tone::Asking, push::LINKS_MISSING.to_string())
        }
    })
}
