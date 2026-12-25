use tako_protocol::pull_request::PullRequests;
use tako_protocol::session::SessionInfo;
use tako_protocol::task::PlanState;

use crate::pull_requests::card::Stage;
use crate::pull_requests::flow::PushFlow;
use crate::pull_requests::push_kind::{PushKind, a_pr_has_new_work, left_out};

pub mod after_merge;
pub mod after_merge_view;
pub mod card;
pub mod draw;
pub mod flow;
pub mod merge_order;
mod progress;
pub mod push_kind;
pub mod review_card;
pub mod sidebar_line;
mod stopped;
pub mod summary;
mod summary_check;
mod summary_check_view;
pub mod tab;
pub mod tab_view;

pub const HOW_TO_INSTALL_GH: &str = "https://github.com/cli/cli#installation";
pub const HOW_TO_INSTALL_GLAB: &str = "https://docs.gitlab.com/cli/";
pub const HOW_TO_TURN_PROTECTION_ON: &str = "https://developer.apple.com/documentation/security/disabling-and-enabling-system-integrity-protection";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Offer {
    OpenPrs,
    PushChanges,
    OpenMorePrs(usize),
}

impl Offer {
    fn of_the_run(latest: &PullRequests) -> Offer {
        let opens_more = latest.progress.iter().all(|repo| repo.added_later);
        match PushKind::of_the_run(latest) {
            PushKind::OpensPrs => Offer::OpenPrs,
            PushKind::SendsChanges if opens_more => Offer::OpenMorePrs(latest.progress.len()),
            PushKind::SendsChanges => Offer::PushChanges,
        }
    }

    fn of_the_next(latest: &PullRequests, stage: Option<Stage>) -> Option<Offer> {
        if PushKind::of_the_next(latest, &latest.draft) == PushKind::OpensPrs {
            return Some(Offer::OpenPrs);
        }
        if a_pr_has_new_work(latest) {
            return Some(Offer::PushChanges);
        }
        let more = left_out(latest, &latest.draft).len();
        if more > 0 {
            return Some(Offer::OpenMorePrs(more));
        }
        let stopped_halfway = matches!(stage, Some(Stage::Failed(..)))
            && PushKind::of_the_run(latest) == PushKind::SendsChanges;
        stopped_halfway.then_some(Offer::PushChanges)
    }
}

pub fn what_you_can_push(flow: &PushFlow, info: &SessionInfo) -> Option<Offer> {
    let latest = flow.latest()?;
    if latest.draft.repos.is_empty() || your_answer_comes_first(info) {
        return None;
    }
    let stage = Stage::of(flow);
    if let Some(Stage::Running(latest)) = stage {
        return Some(Offer::of_the_run(latest));
    }
    if stage.is_none() && !is_at_rest(info) {
        return None;
    }
    Offer::of_the_next(latest, stage)
}

pub fn has_prs_to_open(flow: &PushFlow, info: &SessionInfo) -> bool {
    what_you_can_push(flow, info) == Some(Offer::OpenPrs)
}

fn is_at_rest(info: &SessionInfo) -> bool {
    info.arms.iter().all(|arm| !arm.in_turn)
}

fn your_answer_comes_first(info: &SessionInfo) -> bool {
    info.task.as_ref().is_some_and(|task| {
        let plan_waits = task
            .plan
            .as_ref()
            .is_some_and(|plan| plan.state != PlanState::Approved);
        plan_waits || task.compares.iter().any(|compare| compare.is_open())
    })
}
