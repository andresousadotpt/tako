use rmcp::model::Tool;
use tako_protocol::arm::ArmId;

use super::{concepts, item_add};
use crate::daemon::Daemon;
use crate::learning::scribe_of;

pub fn list(daemon: &Daemon, arm: &ArmId) -> Vec<Tool> {
    let tags = concepts::run_of_a_scribe(daemon, arm);
    let tags = tags.map(|(run, _)| concepts::tool(daemon, &run));
    let makes_items = scribe_of(daemon, arm).map(|_| item_add::tool());
    tags.into_iter().chain(makes_items).collect()
}
