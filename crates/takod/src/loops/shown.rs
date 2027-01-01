use tako_protocol::loop_file::LoopEntry;
use tako_protocol::task::{
    LoopRun, LoopRunState, LoopStopped, Plan, RunStage, RunStageArm, RunStageArmState,
    RunStageKind, RunStageState, SentBack, YourWords,
};

use super::handoff::Handoff;
use super::record::{RunArm, RunArmState, TaskRun};
use super::run::{RunState, Stopped};
use super::start::capitalized;
use crate::learning_session;

const YOU: &str = "You";

pub fn shown(run: &TaskRun, plan: Option<&Plan>) -> LoopRun {
    let entries = run.run.entries.iter().enumerate();
    let shown: Vec<(usize, RunStage)> = entries
        .filter_map(|(at, entry)| Some((at, stage(run, plan, at, entry)?)))
        .collect();
    LoopRun {
        state: state(run, plan),
        sent_back: sent_back(run, &shown),
        your_words: your_words(run),
        shows_evidence: run.learning.shows_evidence(),
        took_seconds: run.learning.took_seconds,
        flash_round_seconds: run.learning.flash_round_seconds,
        no_practice_item: run.learning.scribe_failed && run.learning.items_made == 0,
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
    if run.run.is_yours(stage) {
        return Some(RunStage {
            kind: RunStageKind::You,
            name,
            state: place(run, at, false),
            arms: Vec::new(),
        });
    }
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
        handed_over_no_decisions: state == RunStageArmState::Done
            && run.hands_over_to_a_later_stage(arm)
            && arm.handoff.as_ref().is_some_and(Handoff::has_no_decisions),
    }
}

fn your_words(run: &TaskRun) -> Vec<YourWords> {
    let with_who_reads_them = run.words.iter().map(|words| YourWords {
        to: no_name_twice(run.arms_of(&words.stage).map(|arm| &arm.shown_name)),
        text: words.text.clone(),
    });
    with_who_reads_them
        .filter(|words| !words.to.is_empty())
        .collect()
}

fn who_comes_after_the_gate(run: &TaskRun, plan: Option<&Plan>) -> Vec<String> {
    let entries = run.run.entries.iter().skip(run.run.at + 1);
    let stages = entries.map_while(|entry| match entry {
        LoopEntry::Stage(stage) => Some(capitalized(&stage.name)),
        LoopEntry::PlanGate | LoopEntry::CheckGate { .. } => None,
    });
    let arms = plan.map_or(&[][..], |plan| &plan.arms);
    let who = |stage: String| {
        let own = arms
            .iter()
            .filter(|arm| arm.stage == stage && arm.off.is_none());
        no_name_twice(own.map(|arm| &arm.name))
    };
    stages
        .map(who)
        .find(|names| !names.is_empty())
        .unwrap_or_default()
}

fn no_name_twice<'a>(names: impl Iterator<Item = &'a String>) -> Vec<String> {
    let mut once: Vec<String> = Vec::new();
    for name in names {
        if !once.contains(name) {
            once.push(name.clone());
        }
    }
    once
}

fn state(run: &TaskRun, plan: Option<&Plan>) -> LoopRunState {
    match &run.run.state {
        RunState::Running => LoopRunState::Running,
        RunState::WaitsForGo => LoopRunState::WaitsForGo,
        RunState::WaitsForYou { text } => LoopRunState::WaitsForYou {
            text: text.clone(),
            write_to: who_comes_after_the_gate(run, plan),
        },
        RunState::WaitsForYourPart if learning_session::is_still_to_come(run) => {
            LoopRunState::Running
        }
        RunState::WaitsForYourPart => LoopRunState::WaitsForYourPart,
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
        Stopped::NoSource => LoopStopped::NoSource,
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
