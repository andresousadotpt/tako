use tako_protocol::arm::ArmId;

use crate::agents::requests::Requests;
use crate::attach_methods::arm_record;
use crate::daemon::Daemon;
use crate::loops::record::TaskRun;
use crate::practice::{Calls, calls_in};

pub(super) struct Proof(Vec<(Calls, Option<Requests>)>);

impl Proof {
    pub(super) fn of(daemon: &Daemon, run: &TaskRun) -> Proof {
        let coach = run.learning.coach.as_ref().map(|coach| &coach.arm);
        let scribe = run.learning.scribe.as_ref().map(|scribe| &scribe.arm);
        let arms = run.arms.iter().map(|arm| &arm.arm);
        let arms = arms.chain(coach).chain(scribe);
        Proof(arms.filter_map(|arm| calls_of(daemon, arm)).collect())
    }

    pub(super) fn output_of(&self, command: &str) -> Result<String, String> {
        let mut calls = self.0.iter().rev();
        let output =
            calls.find_map(|(calls, requests)| calls.output_of(command, requests.as_ref()));
        output.ok_or_else(|| format!("No arm ran {command} in this task, or it failed."))
    }

    pub(super) fn opened(&self, url: &str) -> bool {
        let mut calls = self.0.iter();
        calls.any(|(calls, requests)| calls.opened(url, requests.as_ref()))
    }
}

fn calls_of(daemon: &Daemon, arm: &ArmId) -> Option<(Calls, Option<Requests>)> {
    let (_, record) = arm_record(daemon, arm).ok()?;
    let requests = daemon.agents().profile(&record.agent)?.requests;
    let history = daemon.arms().history(arm).ok()?;
    Some((calls_in(&history), requests))
}
