use std::sync::Arc;

use tako_protocol::RpcError;
use tako_protocol::arm::ArmId;

use crate::agents::requests::Requests;
use crate::attach_methods::arm_record;
use crate::daemon::Daemon;
use crate::loops::changes::{self, Diff};
use crate::loops::prompt;
use crate::loops::record::TaskRun;
use crate::practice::{Calls, calls_in};
use crate::{arms, comeback_methods};

pub struct Told<'a> {
    pub arm: &'a ArmId,
    pub first_prompt: &'a str,
}

impl Told<'_> {
    pub async fn hears(
        self,
        daemon: &Arc<Daemon>,
        run: &TaskRun,
        diffs: &[Diff],
        text: impl FnOnce(&[String]) -> String,
        just_before: impl FnOnce(),
    ) -> Result<(), RpcError> {
        let works_in = run.places.first().map(|(repo, _)| repo);
        let text = text(&changes::names_for(daemon, diffs, self.arm, works_in));
        let in_full = prompt::for_a_new_agent_session(self.first_prompt, &text);
        comeback_methods::bring_back(daemon, self.arm).await;
        just_before();
        arms::submit_takos(daemon, self.arm, text, in_full).map(|_| ())
    }
}

pub fn calls_of(daemon: &Daemon, arm: &ArmId) -> Option<(Calls, Option<Requests>)> {
    let (_, record) = arm_record(daemon, arm).ok()?;
    let requests = daemon.agents().profile(&record.agent)?.requests;
    let history = daemon.arms().history(arm).ok()?;
    Some((calls_in(&history), requests))
}
