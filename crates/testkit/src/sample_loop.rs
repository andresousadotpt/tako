use tako_protocol::arm::ArmId;
use tako_protocol::storage::RepoId;
use tako_protocol::task::{
    ArmOff, LoopRun, LoopRunState, LoopStopped, RunStage, RunStageArm, RunStageArmState,
    RunStageKind, RunStageState, SentBack, StepId, Task, YourWords,
};

use crate::sample_task;

const STAGES: [&str; 6] = ["Read", "Plan", "You", "Write", "Test", "Review"];
const READ: usize = 0;
const PLAN: usize = 1;
const WRITE: usize = 3;
const TEST: usize = 4;
const REVIEW: usize = 5;
pub const YOUR_SUMMARY: &str = "A B-tree keeps its keys sorted in wide nodes, so a search reads few pages. A full node splits in two.";
const NO_LIMIT: &str = "The retry has no limit. When the server is down, it calls forever.";
const NO_TEST: &str = "The limit is there now, but no test covers it.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoopMoment {
    Running,
    AtAGate,
    AtTheLastGate,
    AfterYourWords,
    SentBack,
    SaidNoTooOften,
    ArmFailed,
    YouStoppedAnArm,
    Crashed,
    NoResult,
    NoDecisions,
}

pub fn sample_loop(moment: LoopMoment) -> Task {
    let mut task = sample_task("plan-running");
    task.run = Some(run(moment));
    task
}

pub fn sample_loop_with_every_step_done() -> Task {
    let mut task = sample_loop(LoopMoment::SentBack);
    if let Some(run) = &mut task.run {
        run.state = LoopRunState::Done;
        run.sent_back = None;
        for stage in &mut run.stages {
            stage.state = RunStageState::Done;
            for arm in &mut stage.arms {
                arm.state = RunStageArmState::Done;
            }
        }
    }
    if let Some(plan) = &mut task.plan {
        for step in &mut plan.steps {
            step.state = tako_protocol::task::StepState::Done;
        }
    }
    task
}

pub fn sample_loop_with_every_arm_off() -> Task {
    let mut task = sample_task("plan-waiting");
    let mut run = run(LoopMoment::Running);
    run.state = LoopRunState::WaitsForGo;
    run.stages.truncate(WRITE);
    for stage in &mut run.stages {
        stage.state = match stage.kind {
            RunStageKind::Arms => RunStageState::Done,
            RunStageKind::You => RunStageState::Now,
        };
    }
    task.run = Some(run);
    if let Some(plan) = &mut task.plan {
        for arm in &mut plan.arms {
            arm.off = Some(ArmOff::You);
        }
    }
    task
}

fn run(moment: LoopMoment) -> LoopRun {
    use RunStageArmState::{Failed, GaveNoResult, SaidNo, Stopped, Working};
    let writer = |state| arm("writer-1", "Writer", state, Some("s2"));
    let tester = |state| vec![arm("tester-1", "Tester", state, None)];
    let reviewer = |state| vec![arm("reviewer-1", "Reviewer", state, None)];
    match moment {
        LoopMoment::Running => {
            let mut other = arm("writer-2", "Writer", Working, None);
            other.repo = RepoId("github.com/example/web".to_string());
            at(WRITE, LoopRunState::Running, vec![writer(Working), other])
        }
        LoopMoment::AtAGate => at_a_gate(),
        LoopMoment::AtTheLastGate => at_the_last_gate(),
        LoopMoment::AfterYourWords => after_your_words(),
        LoopMoment::SentBack => {
            let mut run = at(WRITE, LoopRunState::Running, vec![writer(Working)]);
            for (place, arms) in [
                (TEST, tester(RunStageArmState::Done)),
                (REVIEW, reviewer(SaidNo)),
            ] {
                run.stages[place].state = RunStageState::Done;
                run.stages[place].arms = arms;
            }
            run.sent_back = Some(SentBack {
                from: REVIEW,
                to: WRITE,
                round: 1,
                most_rounds: 2,
                name: "Reviewer".to_string(),
                why: NO_LIMIT.to_string(),
            });
            run
        }
        LoopMoment::SaidNoTooOften => {
            let why = LoopStopped::SaidNoTooOften {
                name: "Reviewer".to_string(),
                times: 2,
                why: NO_TEST.to_string(),
                back_to: Some("Writer".to_string()),
            };
            at(REVIEW, stopped(why), reviewer(SaidNo))
        }
        LoopMoment::ArmFailed => {
            let why = LoopStopped::ArmFailed {
                name: "Tester".to_string(),
                error: None,
            };
            at(TEST, stopped(why), tester(Failed))
        }
        LoopMoment::YouStoppedAnArm => {
            let why = LoopStopped::ByYou {
                name: "Tester".to_string(),
            };
            at(TEST, stopped(why), tester(Stopped))
        }
        LoopMoment::Crashed => {
            let state = stopped(LoopStopped::TakodCrashed);
            at(WRITE, state, vec![writer(Stopped)])
        }
        LoopMoment::NoDecisions => {
            let mut run = at(WRITE, LoopRunState::Running, vec![writer(Working)]);
            let mut reader = arm("reader-1", "Reader", RunStageArmState::Done, None);
            reader.handed_over_no_decisions = true;
            run.stages[READ].arms = vec![reader];
            run.stages[PLAN].arms =
                vec![arm("splitter-1", "Splitter", RunStageArmState::Done, None)];
            run
        }
        LoopMoment::NoResult => {
            let mut run = at(REVIEW, LoopRunState::Done, reviewer(GaveNoResult));
            run.stages[REVIEW].state = RunStageState::Done;
            run
        }
    }
}

fn stopped(why: LoopStopped) -> LoopRunState {
    LoopRunState::Stopped { why }
}

fn arm(id: &str, name: &str, state: RunStageArmState, step: Option<&str>) -> RunStageArm {
    RunStageArm {
        arm: ArmId(id.to_string()),
        name: name.to_string(),
        repo: RepoId("github.com/example/sync-service".to_string()),
        step: step.map(|step| StepId(step.to_string())),
        state,
        handed_over_no_decisions: false,
    }
}

fn stage(name: &str, state: RunStageState) -> RunStage {
    RunStage {
        kind: if name == "You" {
            RunStageKind::You
        } else {
            RunStageKind::Arms
        },
        name: name.to_string(),
        state,
        arms: Vec::new(),
    }
}

fn at(now: usize, state: LoopRunState, arms: Vec<RunStageArm>) -> LoopRun {
    let stages = STAGES.iter().enumerate().map(|(place, name)| {
        let state = match place.cmp(&now) {
            std::cmp::Ordering::Less => RunStageState::Done,
            std::cmp::Ordering::Equal => RunStageState::Now,
            std::cmp::Ordering::Greater => RunStageState::Next,
        };
        stage(name, state)
    });
    let mut run = LoopRun {
        state,
        stages: stages.collect(),
        sent_back: None,
        your_words: Vec::new(),
    };
    run.stages[now].arms = arms;
    run
}

fn at_the_last_gate() -> LoopRun {
    let mut run = at_a_gate();
    run.state = LoopRunState::WaitsForYou {
        text: Some("Read the map, then press Continue.".to_string()),
        write_to: Vec::new(),
    };
    run.stages.truncate(2);
    run
}

fn after_your_words() -> LoopRun {
    let mut run = at_a_gate();
    run.state = LoopRunState::Running;
    run.stages[1].state = RunStageState::Done;
    run.stages[2].state = RunStageState::Now;
    run.stages[2].arms = vec![arm(
        "reviewer-1",
        "Reviewer",
        RunStageArmState::Working,
        None,
    )];
    run.your_words = vec![YourWords {
        to: vec!["Reviewer".to_string()],
        text: YOUR_SUMMARY.to_string(),
    }];
    run
}

fn at_a_gate() -> LoopRun {
    LoopRun {
        state: LoopRunState::WaitsForYou {
            text: Some("Write the change, then press Continue.".to_string()),
            write_to: vec!["Reviewer".to_string()],
        },
        stages: vec![
            stage("Read", RunStageState::Done),
            stage("You", RunStageState::Now),
            stage("Review", RunStageState::Next),
        ],
        sent_back: None,
        your_words: Vec::new(),
    }
}
