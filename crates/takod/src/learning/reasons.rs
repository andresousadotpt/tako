use serde::{Deserialize, Serialize};
use serde_json::Value;
use tako_protocol::arm::ArmId;
use tako_protocol::explain::LineOfCode;

use super::coach::CoachPart;
use crate::daemon::Daemon;
use crate::learning_session;
use crate::loops::record::TaskRun;

const SAYS_WHAT_IT_WRITES: [&str; 3] = ["rawInput", "rawOutput", "content"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reason {
    pub text: String,
    pub is_right: bool,
    pub why: String,
    pub at: LineOfCode,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reasons {
    pub by: ArmId,
    pub each: Vec<Reason>,
}

pub fn in_no_telling_order(mut reasons: Vec<Reason>) -> Vec<Reason> {
    reasons.sort_by_key(|reason| place_in_no_telling_order(&reason.text));
    reasons
}

pub fn place_in_no_telling_order(text: &str) -> [u8; 32] {
    *blake3::hash(text.as_bytes()).as_bytes()
}

pub fn without_them(daemon: &Daemon, arm: &ArmId, mut update: Value) -> Option<Value> {
    let writes_the_pretest = |run: &TaskRun| learning_session::is_kept_from_you(run, arm);
    let keeps_its_version = |run: &TaskRun| learning_session::keeps_its_version(run, arm);
    let is_the_pretest = daemon.runs().session_where(writes_the_pretest).is_some();
    let says_nothing = is_the_pretest || holds_them(daemon, arm);
    if !says_nothing && daemon.runs().session_where(keeps_its_version).is_none() {
        return Some(update);
    }
    match update["sessionUpdate"].as_str() {
        Some("agent_message_chunk" | "plan") if says_nothing => None,
        Some("agent_thought_chunk") => None,
        Some("tool_call" | "tool_call_update") => {
            if let Some(fields) = update.as_object_mut() {
                for name in SAYS_WHAT_IT_WRITES {
                    fields.remove(name);
                }
            }
            Some(update)
        }
        _ => Some(update),
    }
}

fn holds_them(daemon: &Daemon, arm: &ArmId) -> bool {
    let writes_them = |run: &TaskRun| {
        let coach = run.learning.coach.as_ref();
        run.learning.why_is_a_pick
            && coach.is_some_and(|coach| coach.arm == *arm && coach.part == CoachPart::AsksWhy)
    };
    let wrote_them = |run: &TaskRun| {
        let reasons = run.learning.reasons.as_ref();
        reasons.is_some_and(|reasons| reasons.by == *arm)
    };
    let session = daemon
        .runs()
        .session_where(|run| writes_them(run) || wrote_them(run));
    let task = session.and_then(|session| daemon.task(&session));
    task.is_some_and(|task| task.explain_to_wait_for().is_some())
}
