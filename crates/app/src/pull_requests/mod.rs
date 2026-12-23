use tako_protocol::session::SessionInfo;
use tako_protocol::task::PlanState;

use crate::pull_requests::flow::PushFlow;

pub mod card;
mod draw;
pub mod flow;
pub mod merge_order;
mod progress;
pub mod review_card;
pub mod sidebar_line;
mod stopped;
pub mod summary;

pub const HOW_TO_INSTALL_GH: &str = "https://github.com/cli/cli#installation";
pub const HOW_TO_INSTALL_GLAB: &str = "https://docs.gitlab.com/cli/";
pub const HOW_TO_TURN_PROTECTION_ON: &str = "https://developer.apple.com/documentation/security/disabling-and-enabling-system-integrity-protection";

pub fn has_changes_to_open(flow: &PushFlow, info: &SessionInfo) -> bool {
    let Some(latest) = flow.latest() else {
        return false;
    };
    if latest.draft.repos.is_empty() || your_answer_comes_first(info) {
        return false;
    }
    let shows_a_card = card::shows(flow);
    let is_at_rest = info.arms.iter().all(|arm| !arm.in_turn);
    shows_a_card || (is_at_rest && !flow.every_repo_has_its_pull_request())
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
