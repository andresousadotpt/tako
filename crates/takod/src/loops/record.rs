use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use tako_protocol::arm::ArmId;
use tako_protocol::loop_file::{LoopEntry, LoopStage};
use tako_protocol::model::ModelSetting;
use tako_protocol::storage::RepoId;
use tako_protocol::task::{Intent, StepId, TaskId};
use tako_protocol::types::SessionId;
use tako_redact::redact;

use super::for_task::ForThisTask;
use super::handoff::Handoff;
use super::run::{Next, Run, RunState, StageEnd, Stopped};
use crate::arms::place::Place;
use crate::learning::LearningOfRun;
use crate::learning_session::LearningRun;

const MOST_STEPS_AT_ONCE: usize = 4;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskRun {
    pub task: TaskId,
    pub session: SessionId,
    pub agent: String,
    pub prompt: String,
    pub model: Option<ModelSetting>,
    pub places: Vec<(RepoId, Place)>,
    #[serde(skip)]
    pub is_starting: bool,
    #[serde(default)]
    pub plans_again: bool,
    pub for_task: ForThisTask,
    #[serde(default)]
    pub learning: LearningOfRun,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub learns: Option<LearningRun>,
    pub run: Run,
    pub arms: Vec<RunArm>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub beside: BTreeMap<ArmId, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<WordsAtAGate>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub waiting: Vec<WaitingArm>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub for_a_bot: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WaitingArm {
    pub name: String,
    pub step: StepId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WordsAtAGate {
    pub stage: String,
    pub text: String,
    pub is_read: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunArm {
    pub arm: ArmId,
    pub name: String,
    pub shown_name: String,
    pub stage: String,
    pub repo: RepoId,
    pub own_step: Option<StepId>,
    pub step: Option<StepId>,
    pub steps_done: Vec<StepId>,
    pub writes_the_plan: bool,
    #[serde(default)]
    pub may_edit: bool,
    pub prompt: String,
    pub state: RunArmState,
    pub result: Option<StageResult>,
    pub handoff: Option<Handoff>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunArmState {
    Working,
    RunsAgain,
    SentBack,
    Done,
    Failed,
    Stopped,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StageResult {
    pub passed: bool,
    pub why: String,
}

impl RunArm {
    pub fn ended(&mut self, state: RunArmState, handoff: Option<Handoff>) {
        self.state = state;
        if let Some(new) = handoff {
            self.handoff = Some(match self.handoff.take() {
                Some(earlier) if !self.steps_done.is_empty() => earlier.and(new),
                _ => new,
            });
        }
    }
}

impl TaskRun {
    pub fn redacted(&self, known_values: &[String]) -> TaskRun {
        let mut run = self.clone();
        let hide = |text: &mut String| *text = redact(text, known_values);
        hide(&mut run.prompt);
        for arm in &mut run.arms {
            hide(&mut arm.prompt);
            if let Some(result) = &mut arm.result {
                hide(&mut result.why);
            }
            if let Some(handoff) = &mut arm.handoff {
                hide(&mut handoff.summary);
                hide(&mut handoff.decisions);
                handoff.files.iter_mut().for_each(hide);
            }
        }
        if let Some(coach) = &mut run.learning.coach {
            hide(&mut coach.prompt);
        }
        if let Some(scribe) = &mut run.learning.scribe {
            hide(&mut scribe.prompt);
        }
        for reason in run
            .learning
            .reasons
            .iter_mut()
            .flat_map(|own| &mut own.each)
        {
            hide(&mut reason.text);
            hide(&mut reason.why);
            hide(&mut reason.at.path);
        }
        for own in &mut run.learning.may_become {
            hide(&mut own.what_happened);
            if let Some(fixed) = &mut own.fixed {
                hide(&mut fixed.error);
                hide(&mut fixed.fix);
                hide(&mut fixed.passed_with);
            }
        }
        if let Some(learns) = &mut run.learns {
            learns.texts().into_iter().for_each(hide);
        }
        for words in &mut run.words {
            hide(&mut words.text);
        }
        if let Some(no) = &mut run.run.last_no {
            hide(&mut no.why);
        }
        match &mut run.run.state {
            RunState::Stopped {
                why: Stopped::SaidNoTooOften { why: text, .. },
            }
            | RunState::Stopped {
                why:
                    Stopped::ArmFailed {
                        error: Some(text), ..
                    },
            } => hide(text),
            _ => {}
        }
        run
    }

    pub fn arm(&self, arm: &ArmId) -> Option<&RunArm> {
        self.arms.iter().find(|listed| listed.arm == *arm)
    }

    pub fn shown_name_of(&self, arm: &ArmId) -> Option<&str> {
        let in_a_stage = self.arm(arm).map(|listed| &listed.shown_name);
        in_a_stage
            .or_else(|| self.beside.get(arm))
            .map(String::as_str)
    }

    pub fn says_if_it_passed(&self, arm: &RunArm) -> bool {
        self.run.entries.iter().any(|entry| match entry {
            LoopEntry::Stage(stage) => stage.name == arm.stage && stage.on_fail.is_some(),
            LoopEntry::PlanGate | LoopEntry::CheckGate { .. } => false,
        })
    }

    pub fn finds_the_idea(&self, stage: &str) -> bool {
        let is_first = self.place_of_stage(stage) == Some(0);
        self.learns.is_some() && is_first && !self.explores()
    }

    pub fn explores(&self) -> bool {
        self.learning.intent_of_loop == Some(Intent::Explore)
    }

    pub fn hands_over_to_a_later_stage(&self, arm: &RunArm) -> bool {
        let own = self.place_of_stage(&arm.stage);
        let mut entries = self.run.entries.iter().enumerate();
        entries.any(|(at, entry)| Some(at) > own && matches!(entry, LoopEntry::Stage(_)))
    }

    pub fn waits_for_go_somewhere(&self) -> bool {
        self.run.entries.contains(&LoopEntry::PlanGate)
    }

    pub fn place_in(&self, repo: &RepoId) -> Option<&Place> {
        let place = self.places.iter().find(|(own, _)| own == repo);
        place.map(|(_, place)| place)
    }

    pub fn stop_after_a_crash(&mut self, goes_on: impl Fn(&ArmId) -> bool) -> bool {
        let mut lost = false;
        for arm in &mut self.arms {
            if arm.state == RunArmState::Working && !goes_on(&arm.arm) {
                arm.state = RunArmState::Failed;
                lost = true;
            }
        }
        let someone_works = self
            .arms
            .iter()
            .any(|arm| arm.state == RunArmState::Working);
        let stops = self.run.state == RunState::Running && (lost || !someone_works);
        if stops {
            let why = Stopped::TakodCrashed;
            self.run.state = RunState::Stopped { why };
        }
        lost || stops
    }

    pub fn arm_mut(&mut self, arm: &ArmId) -> Option<&mut RunArm> {
        self.arms.iter_mut().find(|listed| listed.arm == *arm)
    }

    pub fn plan_stage(&self) -> Option<&str> {
        let planner = self.arms.iter().find(|arm| arm.writes_the_plan)?;
        Some(&planner.stage)
    }

    pub fn has_stopped_in_the_plan(&self) -> bool {
        let is_stopped = matches!(self.run.state, RunState::Stopped { .. });
        let here = self.run.stage().map(|stage| stage.name.as_str());
        is_stopped && here.is_some() && here == self.plan_stage()
    }

    pub fn plan_again(&mut self) -> Next {
        let Some(stage) = self.plan_stage().map(str::to_string) else {
            return Next::Wait;
        };
        self.arms.retain(|arm| arm.stage != stage);
        self.plans_again = true;
        self.run.back_to(&stage)
    }

    pub fn arms_of<'a>(&'a self, stage: &'a str) -> impl Iterator<Item = &'a RunArm> {
        self.arms.iter().filter(move |arm| arm.stage == stage)
    }

    pub fn arms_before(&self, stage: &str) -> Vec<ArmId> {
        let here = self.place_of_stage(stage);
        let earlier = |arm: &&RunArm| self.place_of_stage(&arm.stage) < here;
        self.arms
            .iter()
            .filter(earlier)
            .map(|arm| arm.arm.clone())
            .collect()
    }

    pub fn is_before(&self, stage: &str, later: &str) -> bool {
        let later = self.place_of_stage(later);
        later.is_none_or(|later| self.place_of_stage(stage) < Some(later))
    }

    pub fn stage_after_the_result<'a>(&'a self, compare: &'a str) -> Option<&'a str> {
        let last = self.run.entries.iter().rev().find_map(|entry| match entry {
            LoopEntry::Stage(stage) => Some(stage.name.as_str()),
            LoopEntry::PlanGate | LoopEntry::CheckGate { .. } => None,
        });
        self.place_of_stage(compare).map(|_| compare).or(last)
    }

    pub fn last_stage_with_arms_before(&self, stage: &str) -> Option<&str> {
        let end = self.place_of_stage(stage);
        let entries = &self.run.entries[..end.unwrap_or(self.run.entries.len())];
        entries.iter().rev().find_map(|entry| match entry {
            LoopEntry::Stage(stage) if !stage.arms.is_empty() => Some(stage.name.as_str()),
            _ => None,
        })
    }

    pub fn is_past(&self, stage: &str) -> bool {
        self.place_of_stage(stage)
            .is_some_and(|at| at < self.run.at)
    }

    pub fn is_at_the_same_entry_as(&self, other: &TaskRun) -> bool {
        self.task == other.task && self.run.at == other.run.at
    }

    pub fn can_go_on(&self) -> bool {
        self.stage_end().is_some() || self.stage_with_room().is_some()
    }

    pub fn stage_with_room(&self) -> Option<&LoopStage> {
        let can_start = !self.is_starting && !self.waiting.is_empty() && self.has_room();
        self.run.stage().filter(|_| can_start)
    }

    pub fn takes_room(&mut self, own: &WaitingArm) -> bool {
        let takes_it = self.has_room() && self.waiting.contains(own);
        if takes_it {
            self.waiting.retain(|waiting| waiting != own);
        }
        takes_it
    }

    fn has_room(&self) -> bool {
        let working = self
            .arms
            .iter()
            .filter(|arm| arm.own_step.is_some() && arm.state == RunArmState::Working);
        working.count() < MOST_STEPS_AT_ONCE
    }

    pub fn sends_back_to_steps(&mut self, stage: &str) {
        for arm in self.arms.iter_mut().filter(|arm| arm.stage == stage) {
            let Some(step) = arm.own_step.clone() else {
                continue;
            };
            arm.state = RunArmState::SentBack;
            arm.result = None;
            let name = arm.name.clone();
            self.waiting.push(WaitingArm { name, step });
        }
    }

    pub fn stage_end(&self) -> Option<StageEnd> {
        let stage = &self.run.stage()?.name;
        if self.is_starting || !self.waiting.is_empty() {
            return None;
        }
        let still_has_work = |arm: &RunArm| {
            matches!(
                arm.state,
                RunArmState::Working | RunArmState::RunsAgain | RunArmState::SentBack
            )
        };
        if self.arms_of(stage).any(still_has_work) {
            return None;
        }
        let first = |state| self.arms_of(stage).find(|arm| arm.state == state);
        if let Some(failed) = first(RunArmState::Failed) {
            return Some(StageEnd::Failed {
                arm: failed.shown_name.clone(),
            });
        }
        if let Some(stopped) = first(RunArmState::Stopped) {
            return Some(StageEnd::YouStopped {
                arm: stopped.shown_name.clone(),
            });
        }
        let said_no: Vec<(&str, &str)> = self
            .arms_of(stage)
            .filter_map(|arm| {
                let result = arm.result.as_ref().filter(|result| !result.passed)?;
                Some((arm.shown_name.as_str(), result.why.as_str()))
            })
            .collect();
        Some(match said_no.as_slice() {
            [] => StageEnd::Passed,
            _ if self.finds_the_idea(stage) => StageEnd::NoSource,
            [(arm, why)] => StageEnd::SaidNo {
                arm: arm.to_string(),
                why: why.to_string(),
            },
            [(first, _), ..] => StageEnd::SaidNo {
                arm: first.to_string(),
                why: said_no
                    .iter()
                    .map(|(arm, why)| format!("{arm}: {why}"))
                    .collect::<Vec<_>>()
                    .join("\n"),
            },
        })
    }

    pub fn goes_to(&mut self, next: &Next) {
        self.is_starting = *next != Next::Wait;
        let Next::SendBack { to, .. } = next else {
            return;
        };
        let from = self.place_of_stage(&to.name);
        let later: Vec<bool> = self
            .arms
            .iter()
            .map(|arm| self.place_of_stage(&arm.stage) > from)
            .collect();
        for (arm, is_later) in self.arms.iter_mut().zip(later) {
            if is_later && arm.state == RunArmState::Done {
                arm.state = RunArmState::RunsAgain;
            }
        }
    }

    pub fn handoffs_before(&self, stage: &str) -> Vec<(String, Handoff)> {
        let here = self.place_of_stage(stage);
        self.handoffs_of(|at| Some(at) < here)
    }

    pub fn handoffs(&self) -> Vec<(String, Handoff)> {
        self.handoffs_of(|_| true)
    }

    fn handoffs_of(&self, counts: impl Fn(usize) -> bool) -> Vec<(String, Handoff)> {
        let mut earlier: Vec<(usize, &RunArm, &Handoff)> = self
            .arms
            .iter()
            .filter_map(|arm| Some((self.place_of_stage(&arm.stage)?, arm, arm.handoff.as_ref()?)))
            .filter(|(at, ..)| counts(*at))
            .collect();
        earlier.sort_by_key(|(at, ..)| *at);
        let last = earlier.last().map(|(at, ..)| *at);
        earlier
            .into_iter()
            .map(|(at, arm, handoff)| {
                let given = if Some(at) == last {
                    handoff.clone()
                } else {
                    handoff.without_summary()
                };
                (arm.shown_name.clone(), given)
            })
            .collect()
    }

    pub fn takes_words(&mut self, stage: &str, text: &str) {
        self.words.push(WordsAtAGate {
            stage: stage.to_string(),
            text: text.to_string(),
            is_read: false,
        });
    }

    pub fn words_for(&self, stage: &str) -> Option<String> {
        self.joined_words(stage, |_| true)
    }

    pub fn new_words_for(&self, stage: &str) -> Option<String> {
        self.joined_words(stage, |words| !words.is_read)
    }

    fn joined_words(&self, stage: &str, counts: fn(&WordsAtAGate) -> bool) -> Option<String> {
        let own = self.words.iter().filter(|words| words.stage == stage);
        let texts: Vec<&str> = own
            .filter(|words| counts(words))
            .map(|words| words.text.as_str())
            .collect();
        (!texts.is_empty()).then(|| texts.join("\n\n"))
    }

    pub fn words_are_read(&mut self, stage: &str) {
        for words in self.words.iter_mut().filter(|words| words.stage == stage) {
            words.is_read = true;
        }
    }

    pub fn leave_out_who_plays_no_more(&mut self, stage: &str) {
        let waiting = &self.waiting;
        let waits = |arm: &RunArm| {
            waiting
                .iter()
                .any(|own| own.name == arm.name && Some(&own.step) == arm.own_step.as_ref())
        };
        self.arms.retain(|arm| {
            let was_to_run = matches!(arm.state, RunArmState::RunsAgain | RunArmState::SentBack);
            arm.stage != stage || !was_to_run || waits(arm)
        });
    }

    fn place_of_stage(&self, name: &str) -> Option<usize> {
        let is_it =
            |entry: &LoopEntry| matches!(entry, LoopEntry::Stage(stage) if stage.name == name);
        self.run.entries.iter().position(is_it)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn run_with(arm_states: &[&str]) -> TaskRun {
        let arms: Vec<_> = arm_states
            .iter()
            .enumerate()
            .map(|(number, state)| {
                json!({
                    "arm": format!("maker-{number}"), "name": "maker", "shown_name": "maker",
                    "stage": "write", "repo": "github.com/example/api", "state": state,
                    "step": null, "steps_done": [], "own_step": null, "handoff": null,
                    "result": null, "writes_the_plan": false, "prompt": "",
                })
            })
            .collect();
        let stage = json!({
            "kind": "stage", "name": "write", "arms": ["maker"], "runs": "once",
            "model": null, "on_fail": null,
        });
        let run = json!({
            "task": "task-1", "session": "retry", "agent": "codex", "prompt": "Add retry.",
            "model": null, "places": [], "arms": arms,
            "for_task": {
                "picked_by": "you", "names_only_docs": false, "repos": 1,
                "found": {
                    "intent": "feature", "area": null, "known": false, "stakes": "low",
                },
            },
            "run": {
                "loop_name": "quick", "entries": [stage], "at": 0, "times_back": {},
                "last_no": null, "state": { "is": "running" },
            },
        });
        serde_json::from_value(run).unwrap()
    }

    fn after_a_crash(arm_states: &[&str], goes_on: bool) -> RunState {
        let mut run = run_with(arm_states);
        run.stop_after_a_crash(|_| goes_on);
        run.run.state
    }

    #[test]
    fn an_answer_counts_only_for_the_entry_it_was_about() {
        let answered = run_with(&["working"]);
        assert!(answered.is_at_the_same_entry_as(&answered));

        let mut went_on = answered.clone();
        went_on.run.at += 1;
        assert!(!went_on.is_at_the_same_entry_as(&answered));

        let mut another_task = answered.clone();
        another_task.task = TaskId("task-2".to_string());
        assert!(!another_task.is_at_the_same_entry_as(&answered));
    }

    #[test]
    fn a_crash_stops_the_loop_unless_an_arm_goes_on() {
        let stopped = RunState::Stopped {
            why: Stopped::TakodCrashed,
        };
        assert_eq!(after_a_crash(&["working"], true), RunState::Running);
        assert_eq!(after_a_crash(&["working", "done"], true), RunState::Running);
        assert_eq!(after_a_crash(&["working"], false), stopped);
    }

    #[test]
    fn a_crash_between_two_stages_stops_the_loop_too() {
        for arms in [&["done"][..], &[]] {
            let state = after_a_crash(arms, true);
            assert!(matches!(state, RunState::Stopped { .. }), "{arms:?}");
        }
    }

    fn with_steps(arm_states: &[&str], waiting: usize) -> TaskRun {
        let mut run = run_with(arm_states);
        for (number, arm) in run.arms.iter_mut().enumerate() {
            arm.own_step = Some(StepId(format!("step-{number}")));
        }
        run.waiting = (0..waiting)
            .map(|number| WaitingArm {
                name: "maker".to_string(),
                step: StepId(format!("step-{}", arm_states.len() + number)),
            })
            .collect();
        run
    }

    #[test]
    fn a_waiting_step_starts_when_fewer_than_four_work() {
        let has_room =
            |arms: &[&str], waiting| with_steps(arms, waiting).stage_with_room().is_some();
        assert!(!has_room(&["working"; 4], 1));
        assert!(has_room(&["working", "working", "working", "done"], 1));
        assert!(has_room(&["working", "working", "working", "failed"], 1));
        assert!(!has_room(&["working"], 0));
    }

    #[test]
    fn a_step_that_waits_no_more_takes_no_room() {
        let mut run = with_steps(&["working"], 2);
        let own = run.waiting[0].clone();

        assert!(run.takes_room(&own));
        assert!(!run.takes_room(&own));
        assert_eq!(run.waiting.len(), 1);
    }

    #[test]
    fn a_stage_ends_only_when_no_step_waits() {
        assert_eq!(with_steps(&["done"], 1).stage_end(), None);
        assert_eq!(with_steps(&["done"], 0).stage_end(), Some(StageEnd::Passed));
    }

    #[test]
    fn steps_that_get_work_back_wait_for_room_too() {
        let mut run = with_steps(&["done"; 5], 0);

        run.sends_back_to_steps("write");

        assert_eq!(run.waiting.len(), 5);
        assert_eq!(run.stage_end(), None);
        run.waiting.truncate(1);
        run.leave_out_who_plays_no_more("write");
        assert_eq!(run.arms.len(), 1);
    }
}
