use tako_protocol::arm::ArmId;
use tako_protocol::learning_session::Pretest;
use tako_protocol::task::{LoopRun, LoopRunState, LoopStopped, RunStage, RunStageState, Task};

use super::trace;
use crate::labels::trace::NEXT_HOP;
use crate::labels::{explain, learning_session as texts};

const TRACE: &str = "Trace";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Step {
    Pick,
    Pretest,
    DoIt,
    Explain,
    Review,
    Close,
}

impl Step {
    fn that_starts_with(stage: &RunStage) -> Option<Step> {
        match stage.name.as_str() {
            "Read" | "Pretest" => Some(Step::Pretest),
            "You" | "Write" | TRACE => Some(Step::DoIt),
            "Explain" => Some(Step::Explain),
            "Due" => Some(Step::Review),
            "Close" | "Keep" => Some(Step::Close),
            _ => None,
        }
    }

    pub fn place(self) -> usize {
        self as usize
    }
}

pub fn step_now(run: &LoopRun) -> Option<Step> {
    let has_no_source = LoopRunState::Stopped {
        why: LoopStopped::NoSource,
    };
    if run.state == LoopRunState::Done {
        return None;
    }
    if run.state == has_no_source {
        return Some(Step::Pick);
    }
    let now = run
        .stages
        .iter()
        .position(|stage| stage.state == RunStageState::Now);
    let so_far = now.map_or(0, |now| now + 1);
    let step = run.stages[..so_far]
        .iter()
        .filter_map(Step::that_starts_with)
        .next_back();
    Some(step.unwrap_or(Step::Pretest))
}

pub fn traces_a_path(run: &LoopRun) -> bool {
    run.stages.iter().any(|stage| stage.name == TRACE)
}

pub fn is_done(task: &Task) -> bool {
    let run = task.run.as_ref();
    run.is_some_and(|run| run.state == LoopRunState::Done)
}

pub fn step_of(task: &Task) -> Option<Step> {
    task.learning.as_ref()?;
    step_now(task.run.as_ref()?)
}

pub fn waits_for_your_part(task: &Task) -> bool {
    let run = task.run.as_ref();
    let waits = run.is_some_and(|run| run.state == LoopRunState::WaitsForYourPart);
    waits && step_of(task) == Some(Step::DoIt)
}

pub fn what_a_lesson_waits_for(task: &Task) -> Option<&'static str> {
    let own = task.learning.as_ref()?;
    let run = task.run.as_ref()?;
    if run.state != LoopRunState::WaitsForYourPart {
        return None;
    }
    let guesses = matches!(own.pretest, Some(Pretest::Asks { .. }));
    Some(match step_of(task)? {
        Step::Pretest if guesses => texts::GUESS_FIRST,
        Step::DoIt if trace::asks(task) => NEXT_HOP,
        Step::DoIt if task.open_blank().is_some() => texts::ONE_PART_IS_YOURS,
        Step::Explain => explain::EXPLAIN_IT_BACK,
        Step::Review => texts::DUE_ITEMS,
        Step::Close => texts::UNCLEAR,
        Step::Pick | Step::Pretest | Step::DoIt => texts::GO_ON,
    })
}

pub fn is_before_you_learn(task: &Task) -> bool {
    matches!(step_of(task), Some(Step::Pick | Step::Pretest))
}

pub fn arm_to_show(task: &Task) -> Option<&ArmId> {
    task.learning.as_ref()?;
    let teaches = |stage: &&RunStage| {
        let step = Step::that_starts_with(stage);
        stage.state != RunStageState::Next && step != Some(Step::Close)
    };
    let stages = task.run.as_ref()?.stages.iter().filter(teaches);
    let mut arms = stages.flat_map(|stage| &stage.arms).map(|arm| &arm.arm);
    arms.next_back()
}
