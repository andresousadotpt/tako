use tako_protocol::session::SessionInfo;
use tako_protocol::task::PlanState;

use crate::pull_requests::card::Stage;
use crate::pull_requests::flow::PushFlow;
use crate::pull_requests::push_kind::{PushKind, with_new_work};

pub mod card;
mod draw;
pub mod flow;
pub mod merge_order;
mod progress;
pub mod push_kind;
pub mod review_card;
pub mod sidebar_line;
mod stopped;
pub mod summary;

pub const HOW_TO_INSTALL_GH: &str = "https://github.com/cli/cli#installation";
pub const HOW_TO_INSTALL_GLAB: &str = "https://docs.gitlab.com/cli/";
pub const HOW_TO_TURN_PROTECTION_ON: &str = "https://developer.apple.com/documentation/security/disabling-and-enabling-system-integrity-protection";

pub fn what_you_can_push(flow: &PushFlow, info: &SessionInfo) -> Option<PushKind> {
    let latest = flow.latest()?;
    if latest.draft.repos.is_empty() || your_answer_comes_first(info) {
        return None;
    }
    let stage = Stage::of(flow);
    if let Some(Stage::Running(latest)) = stage {
        return Some(PushKind::of_the_run(latest));
    }
    if stage.is_none() && !is_at_rest(info) {
        return None;
    }
    let kind = PushKind::of_the_next(latest, &latest.draft);
    let has_something = match kind {
        PushKind::OpensPrs => true,
        PushKind::SendsChanges => {
            let stopped_halfway = matches!(stage, Some(Stage::Failed(..)))
                && PushKind::of_the_run(latest) == PushKind::SendsChanges;
            stopped_halfway || !with_new_work(latest, &latest.draft).is_empty()
        }
    };
    has_something.then_some(kind)
}

pub fn has_prs_to_open(flow: &PushFlow, info: &SessionInfo) -> bool {
    what_you_can_push(flow, info) == Some(PushKind::OpensPrs)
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
