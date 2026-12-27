use tako_protocol::loop_file::LoopEntry;
use tako_protocol::task::{
    LoopRun, LoopRunState, LoopStopped, Plan, RunStage, RunStageArm, RunStageArmState,
    RunStageKind, RunStageState, SentBack,
};

use super::record::{RunArm, RunArmState, TaskRun};
use super::run::{RunState, Stopped};
use super::start::capitalized;

const YOU: &str = "You";

pub fn shown(run: &TaskRun, plan: Option<&Plan>) -> LoopRun {
    let entries = run.run.entries.iter().enumerate();
    let shown: Vec<(usize, RunStage)> = entries
        .filter_map(|(at, entry)| Some((at, stage(run, plan, at, entry)?)))
        .collect();
    LoopRun {
        state: state(run),
        sent_back: sent_back(run, &shown),
        stages: shown.into_iter().map(|(_, stage)| stage).collect(),
    }
}

fn stage(run: &TaskRun, plan: Option<&Plan>, at: usize, entry: &LoopEntry) -> Option<RunStage> {
    let LoopEntry::Stage(stage) = entry else {
        return Some(RunStage {
            kind: RunStageKind::You,
            name: YOU.to_string(),
            state: place(run, at, false),
            arms: Vec::new(),
        });
    };
    let name = capitalized(&stage.name);
    let arms: Vec<RunStageArm> = run
        .arms_of(&stage.name)
        .map(|arm| shown_arm(run, arm))
        .collect();
    let has_an_arm_on = |plan: &Plan| {
        let mut own = plan.arms.iter().filter(|arm| arm.stage == name);
        own.any(|arm| arm.off.is_none())
    };
    let is_still_to_come = at >= run.run.at && plan.is_some_and(has_an_arm_on);
    (!arms.is_empty() || is_still_to_come).then(|| RunStage {
        kind: RunStageKind::Arms,
        state: place(run, at, !arms.is_empty()),
        name,
        arms,
    })
}

fn place(run: &TaskRun, at: usize, has_run: bool) -> RunStageState {
    let now = run.run.at;
    if at == now {
        RunStageState::Now
    } else if at < now || has_run {
        RunStageState::Done
    } else {
        RunStageState::Next
    }
}

fn shown_arm(run: &TaskRun, arm: &RunArm) -> RunStageArm {
    let state = match (arm.state, &arm.result) {
        (RunArmState::Working, _) => RunStageArmState::Working,
        (RunArmState::Failed, _) => RunStageArmState::Failed,
        (RunArmState::Stopped, _) => RunStageArmState::Stopped,
        (_, Some(result)) if !result.passed => RunStageArmState::SaidNo,
        (_, None) if run.says_if_it_passed(arm) => RunStageArmState::GaveNoResult,
        _ => RunStageArmState::Done,
    };
    RunStageArm {
        arm: arm.arm.clone(),
        name: arm.shown_name.clone(),
        repo: arm.repo.clone(),
        step: arm.step.clone(),
        state,
    }
}

fn state(run: &TaskRun) -> LoopRunState {
    match &run.run.state {
        RunState::Running => LoopRunState::Running,
        RunState::WaitsForGo => LoopRunState::WaitsForGo,
        RunState::WaitsForYou { text } => LoopRunState::WaitsForYou { text: text.clone() },
        RunState::Stopped { why } => LoopRunState::Stopped {
            why: stopped(run, why),
        },
        RunState::Done => LoopRunState::Done,
    }
}

fn stopped(run: &TaskRun, why: &Stopped) -> LoopStopped {
    match why {
        Stopped::ArmFailed { arm, error } => LoopStopped::ArmFailed {
            name: arm.clone(),
            error: error.clone(),
        },
        Stopped::ByYou { arm } => LoopStopped::ByYou { name: arm.clone() },
        Stopped::SaidNoTooOften { arm, why } => LoopStopped::SaidNoTooOften {
            name: arm.clone(),
            times: 1 + run
                .run
                .stage()
                .map_or(0, |stage| times_back(run, &stage.name)),
            why: why.clone(),
            back_to: who_can_change_it(run),
        },
        Stopped::TakodCrashed => LoopStopped::TakodCrashed,
    }
}

fn who_can_change_it(run: &TaskRun) -> Option<String> {
    let back = run.run.stage()?.on_fail.as_ref()?;
    let arm = run.arms_of(&back.stage).next()?;
    Some(arm.shown_name.clone())
}

fn times_back(run: &TaskRun, stage: &str) -> u32 {
    run.run.times_back.get(stage).copied().map_or(0, u32::from)
}

fn sent_back(run: &TaskRun, shown: &[(usize, RunStage)]) -> Option<SentBack> {
    let no = run.run.last_no.as_ref()?;
    let entry_of = |name: &str| {
        run.run
            .entries
            .iter()
            .enumerate()
            .find_map(|(at, entry)| match entry {
                LoopEntry::Stage(stage) if stage.name == name => Some((at, stage)),
                _ => None,
            })
    };
    let (from, stage) = entry_of(&no.stage)?;
    let (to, _) = entry_of(&no.back_to)?;
    if run.run.at >= from {
        return None;
    }
    let index = |entry: usize| shown.iter().position(|(at, _)| *at == entry);
    Some(SentBack {
        from: index(from)?,
        to: index(to)?,
        round: times_back(run, &no.stage),
        most_rounds: u32::from(stage.on_fail.as_ref()?.most_times),
        name: no.arm.clone(),
        why: no.why.clone(),
    })
}
