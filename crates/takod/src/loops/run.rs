use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use tako_protocol::loop_file::{LoopEntry, LoopStage};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Run {
    pub loop_name: String,
    pub entries: Vec<LoopEntry>,
    pub at: usize,
    pub times_back: BTreeMap<String, u8>,
    pub last_no: Option<SaidNo>,
    pub state: RunState,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stages_of_yours: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub goes_straight_to: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaidNo {
    pub stage: String,
    pub back_to: String,
    pub arm: String,
    pub why: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "is")]
pub enum RunState {
    Running,
    WaitsForGo,
    WaitsForYou { text: Option<String> },
    WaitsForYourPart,
    Stopped { why: Stopped },
    Done,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum Stopped {
    ArmFailed { arm: String, error: Option<String> },
    ByYou { arm: String },
    SaidNoTooOften { arm: String, why: String },
    TakodCrashed,
    NoSource,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StageEnd {
    Passed,
    SaidNo { arm: String, why: String },
    Failed { arm: String },
    YouStopped { arm: String },
    NoSource,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Next {
    Start(LoopStage),
    StartWaiting(LoopStage),
    SendBack { to: LoopStage, why: String },
    Wait,
}

impl Run {
    pub fn new(loop_name: String, entries: Vec<LoopEntry>) -> Run {
        Run {
            loop_name,
            entries,
            at: 0,
            times_back: BTreeMap::new(),
            last_no: None,
            state: RunState::Running,
            stages_of_yours: Vec::new(),
            goes_straight_to: None,
        }
    }

    pub fn waits_in(self, stages: &[&str]) -> Run {
        Run {
            stages_of_yours: stages.iter().map(ToString::to_string).collect(),
            ..self
        }
    }

    pub fn start(&mut self, has_arms: impl Fn(&LoopStage) -> bool) -> Next {
        self.enter(has_arms)
    }

    pub fn stage_ended(&mut self, end: StageEnd, has_arms: impl Fn(&LoopStage) -> bool) -> Next {
        match end {
            StageEnd::Passed => self.go_past(has_arms),
            StageEnd::SaidNo { arm, why } => self.go_back(arm, why, has_arms),
            StageEnd::Failed { arm } => self.stop(Stopped::ArmFailed { arm, error: None }),
            StageEnd::YouStopped { arm } => self.stop(Stopped::ByYou { arm }),
            StageEnd::NoSource => self.stop(Stopped::NoSource),
        }
    }

    pub fn go_on(&mut self, has_arms: impl Fn(&LoopStage) -> bool) -> Next {
        match &self.state {
            RunState::Stopped {
                why: Stopped::ArmFailed { .. } | Stopped::TakodCrashed,
            } => self.enter(has_arms),
            RunState::Stopped { .. }
            | RunState::WaitsForGo
            | RunState::WaitsForYou { .. }
            | RunState::WaitsForYourPart => self.go_past(has_arms),
            RunState::Running | RunState::Done => Next::Wait,
        }
    }

    pub fn wait_for_your_part(&mut self) -> Next {
        self.wait(RunState::WaitsForYourPart)
    }

    pub fn waits_no_more_for_your_part(&mut self) {
        if self.state == RunState::WaitsForYourPart {
            self.state = RunState::Running;
        }
    }

    pub fn works_again_in(&mut self, stage: &str) {
        if matches!(self.state, RunState::Stopped { .. })
            && let Some((at, _)) = self.stage_up_to_here(stage)
        {
            self.at = at;
            self.state = RunState::Running;
        }
    }

    pub fn back_to(&mut self, stage: &str) -> Next {
        let Some((at, stage)) = self.stage_up_to_here(stage) else {
            return Next::Wait;
        };
        let stage = stage.clone();
        self.at = at;
        self.state = RunState::Running;
        Next::Start(stage)
    }

    pub fn leave_the_stage(&mut self, has_arms: impl Fn(&LoopStage) -> bool) -> Next {
        self.go_past(has_arms)
    }

    pub fn is_up_to(&self, stage_of_yours: &str) -> bool {
        let mut to_come = self.entries.iter().skip(self.at).filter_map(as_stage);
        to_come.any(|stage| stage.name == stage_of_yours && self.is_yours(stage))
    }

    pub fn stage(&self) -> Option<&LoopStage> {
        as_stage(self.entries.get(self.at)?)
    }

    fn go_past(&mut self, has_arms: impl Fn(&LoopStage) -> bool) -> Next {
        self.at += 1;
        self.enter(has_arms)
    }

    fn enter(&mut self, has_arms: impl Fn(&LoopStage) -> bool) -> Next {
        self.at = self.at.max(self.straight_to().unwrap_or(0));
        while let Some(entry) = self.entries.get(self.at) {
            match entry {
                LoopEntry::PlanGate => return self.wait(RunState::WaitsForGo),
                LoopEntry::CheckGate { text } => {
                    let text = text.clone();
                    return self.wait(RunState::WaitsForYou { text });
                }
                LoopEntry::Stage(stage) if has_arms(stage) => {
                    self.state = RunState::Running;
                    return Next::Start(stage.clone());
                }
                LoopEntry::Stage(stage) if self.is_yours(stage) => {
                    return self.wait(RunState::WaitsForYourPart);
                }
                LoopEntry::Stage(_) => self.at += 1,
            }
        }
        self.wait(RunState::Done)
    }

    fn straight_to(&self) -> Option<usize> {
        let wanted = self.goes_straight_to.as_ref()?;
        let mut entries = self.entries.iter();
        entries.position(|entry| as_stage(entry).is_some_and(|stage| stage.name == *wanted))
    }

    pub fn is_yours(&self, stage: &LoopStage) -> bool {
        stage.arms.is_empty() && self.stages_of_yours.contains(&stage.name)
    }

    fn go_back(&mut self, arm: String, why: String, has_arms: impl Fn(&LoopStage) -> bool) -> Next {
        let Some((from, at, to)) = self.way_back().filter(|(_, _, to)| has_arms(to)) else {
            return self.stop(Stopped::SaidNoTooOften { arm, why });
        };
        self.last_no = Some(SaidNo {
            stage: from.clone(),
            back_to: to.name.clone(),
            arm,
            why: why.clone(),
        });
        *self.times_back.entry(from).or_default() += 1;
        self.at = at;
        self.state = RunState::Running;
        Next::SendBack { to, why }
    }

    fn way_back(&self) -> Option<(String, usize, LoopStage)> {
        let stage = self.stage()?;
        let back = stage.on_fail.as_ref()?;
        let times = self.times_back.get(&stage.name).copied().unwrap_or(0);
        if times >= back.most_times {
            return None;
        }
        let (at, to) = self.stage_up_to_here(&back.stage)?;
        Some((stage.name.clone(), at, to.clone()))
    }

    fn stage_up_to_here(&self, name: &str) -> Option<(usize, &LoopStage)> {
        let so_far = self.entries.iter().enumerate().take(self.at + 1);
        so_far
            .filter_map(|(at, entry)| Some((at, as_stage(entry)?)))
            .find(|(_, stage)| stage.name == name)
    }

    fn stop(&mut self, why: Stopped) -> Next {
        self.wait(RunState::Stopped { why })
    }

    fn wait(&mut self, state: RunState) -> Next {
        self.state = state;
        Next::Wait
    }
}

fn as_stage(entry: &LoopEntry) -> Option<&LoopStage> {
    match entry {
        LoopEntry::Stage(stage) => Some(stage),
        LoopEntry::PlanGate | LoopEntry::CheckGate { .. } => None,
    }
}

#[cfg(test)]
mod tests {
    use tako_protocol::loop_file::StageRuns;

    use super::*;
    use crate::definitions::shipped_loops;

    fn run_of(name: &str) -> Run {
        let shipped = shipped_loops().into_iter().find(|own| own.name == name);
        Run::new(name.to_string(), shipped.unwrap().fields.entries)
    }

    fn named(stage: &LoopStage) -> bool {
        !stage.arms.is_empty()
    }

    fn started(next: Next) -> String {
        match next {
            Next::Start(stage) => stage.name,
            other => panic!("{other:?} starts no stage"),
        }
    }

    fn said_no() -> StageEnd {
        StageEnd::SaidNo {
            arm: "reviewer".to_string(),
            why: "The retry has no limit.".to_string(),
        }
    }

    fn in_review() -> Run {
        let mut run = run_of("feature");
        run.at = run
            .entries
            .iter()
            .position(|entry| as_stage(entry).is_some_and(|stage| stage.name == "review"))
            .unwrap();
        run
    }

    fn pass_to_review(run: &mut Run) {
        assert_eq!(started(run.stage_ended(StageEnd::Passed, named)), "test");
        assert_eq!(started(run.stage_ended(StageEnd::Passed, named)), "review");
    }

    #[test]
    fn the_feature_loop_runs_its_stages_in_order_and_waits_for_go() {
        let mut run = run_of("feature");

        assert_eq!(started(run.start(named)), "read");
        assert_eq!(started(run.stage_ended(StageEnd::Passed, named)), "plan");
        assert_eq!(run.stage_ended(StageEnd::Passed, named), Next::Wait);
        assert_eq!(run.state, RunState::WaitsForGo);
        assert_eq!(started(run.go_on(named)), "write");
        pass_to_review(&mut run);
        assert_eq!(run.stage_ended(StageEnd::Passed, named), Next::Wait);
        assert_eq!(run.state, RunState::Done);
    }

    #[test]
    fn a_check_gate_keeps_its_text_and_waits_for_you() {
        let mut run = run_of("refactor");
        run.start(named);

        run.stage_ended(StageEnd::Passed, named);

        let text = Some("Write the change, then press Continue.".to_string());
        assert_eq!(run.state, RunState::WaitsForYou { text });
        assert_eq!(started(run.go_on(named)), "review");
    }

    #[test]
    fn a_stage_whose_arms_are_all_off_is_skipped() {
        let mut run = run_of("urgent");

        let next = run.start(|stage| stage.name != "write");

        assert_eq!(started(next), "test");
    }

    #[test]
    fn a_loop_with_every_arm_off_is_done_at_once() {
        let mut run = run_of("urgent");

        assert_eq!(run.start(|_| false), Next::Wait);
        assert_eq!(run.state, RunState::Done);
    }

    #[test]
    fn your_part_holds_up_the_next_stage() {
        let mut run = run_of("feature");
        run.start(named);
        run.stage_ended(StageEnd::Passed, named);
        run.stage_ended(StageEnd::Passed, named);
        assert_eq!(started(run.go_on(named)), "write");

        assert_eq!(run.wait_for_your_part(), Next::Wait);
        assert_eq!(run.stage().unwrap().name, "write");
        assert_eq!(started(run.go_on(named)), "test");
    }

    fn learning_loop(pretest_arms: &[&str]) -> Vec<LoopEntry> {
        let stage = |name: &str, arms: &[&str]| {
            LoopEntry::Stage(LoopStage {
                name: name.to_string(),
                arms: arms.iter().map(ToString::to_string).collect(),
                prompt: None,
                question: None,
                runs: StageRuns::Once,
                model: None,
                on_fail: None,
            })
        };
        vec![
            stage("read", &["researcher"]),
            stage("pretest", pretest_arms),
            stage("write", &["writer"]),
        ]
    }

    #[test]
    fn a_stage_of_yours_waits_only_in_a_learning_session() {
        let run = |arms: &[&str]| Run::new("learning".to_string(), learning_loop(arms));
        let mut learns = run(&[]).waits_in(&["pretest"]);
        learns.start(named);
        assert!(learns.is_up_to("pretest"));

        assert_eq!(learns.stage_ended(StageEnd::Passed, named), Next::Wait);
        assert_eq!(learns.state, RunState::WaitsForYourPart);
        assert_eq!(started(learns.go_on(named)), "write");
        assert!(!learns.is_up_to("pretest"));

        let mut builds = run(&[]);
        builds.start(named);
        let next = builds.stage_ended(StageEnd::Passed, named);
        assert_eq!(started(next), "write");

        let mut has_arms = run(&["coach"]).waits_in(&["pretest"]);
        has_arms.start(named);
        let next = has_arms.stage_ended(StageEnd::Passed, named);
        assert_eq!(started(next), "pretest");
    }

    #[test]
    fn work_goes_back_twice_and_then_the_loop_stops() {
        let mut run = in_review();
        for _ in 0..2 {
            let Next::SendBack { to, why } = run.stage_ended(said_no(), named) else {
                panic!("the work didn't go back");
            };
            assert_eq!(
                (to.name.as_str(), why.as_str()),
                ("write", "The retry has no limit.")
            );
            assert_eq!(run.state, RunState::Running);
            pass_to_review(&mut run);
        }

        assert_eq!(run.stage_ended(said_no(), named), Next::Wait);

        let why = Stopped::SaidNoTooOften {
            arm: "reviewer".to_string(),
            why: "The retry has no limit.".to_string(),
        };
        assert_eq!(run.state, RunState::Stopped { why });
        run.go_on(named);
        assert_eq!(run.state, RunState::Done);
    }

    #[test]
    fn work_never_goes_back_to_arms_that_are_off() {
        let mut run = in_review();

        let next = run.stage_ended(said_no(), |stage| stage.name != "write");

        assert_eq!(next, Next::Wait);
        assert!(matches!(run.state, RunState::Stopped { .. }));
    }

    #[test]
    fn go_on_runs_a_failed_stage_again_and_leaves_a_stopped_arm_behind() {
        let arm = "tester".to_string();
        let ends = [
            (StageEnd::Failed { arm: arm.clone() }, "test"),
            (StageEnd::YouStopped { arm }, "review"),
        ];

        for (end, then) in ends {
            let mut run = in_review();
            run.at -= 1;
            assert_eq!(run.stage_ended(end, named), Next::Wait);
            assert_eq!(started(run.go_on(named)), then);
        }
    }

    #[test]
    fn go_on_does_nothing_while_the_loop_runs_or_when_it_is_done() {
        for state in [RunState::Running, RunState::Done] {
            let mut run = in_review();
            run.state = state;
            let before = run.clone();

            assert_eq!(run.go_on(named), Next::Wait);
            assert_eq!(run, before);
        }
    }

    #[test]
    fn a_prompt_to_an_earlier_arm_goes_on_from_its_stage() {
        let mut run = in_review();
        run.times_back.insert("review".to_string(), 2);
        run.stage_ended(said_no(), named);

        run.works_again_in("write");

        assert_eq!(run.state, RunState::Running);
        pass_to_review(&mut run);
    }

    #[test]
    fn a_prompt_to_an_arm_of_a_later_or_unknown_stage_changes_nothing() {
        let mut run = in_review();
        run.stage_ended(
            StageEnd::Failed {
                arm: "reviewer".to_string(),
            },
            named,
        );
        let before = run.clone();

        run.works_again_in("keep");
        run.works_again_in("nope");

        assert_eq!(run, before);
    }

    #[test]
    fn a_run_reads_back_from_its_file() {
        let mut run = in_review();
        run.stage_ended(said_no(), named);
        run.stage_ended(
            StageEnd::YouStopped {
                arm: "writer".to_string(),
            },
            named,
        );

        let text = serde_json::to_string(&run).unwrap();

        assert_eq!(serde_json::from_str::<Run>(&text).unwrap(), run);
    }
}
