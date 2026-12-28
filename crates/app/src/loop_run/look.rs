use tako_protocol::task::{
    LoopRun, LoopRunState, LoopStopped, Plan, RunStage, RunStageArm, RunStageArmState,
    RunStageKind, RunStageState,
};
use tako_terminal::visible;

use crate::labels;
use crate::parts::stage_strip::{StageLook, StagePill, StageStrip, WayBack};

pub fn strip(run: &LoopRun, plan: Option<&Plan>) -> StageStrip {
    StageStrip {
        name: plan.map(|plan| labels::task::loop_name(&plan.loop_choice.runs).into()),
        pills: (0..run.stages.len())
            .map(|place| pill(run, place))
            .collect(),
        way_back: run.sent_back.as_ref().map(|back| WayBack {
            from: back.from,
            to: back.to,
            label: labels::loop_run::round(back.round, back.most_rounds).into(),
        }),
    }
}

pub fn in_one_line(strip: StageStrip) -> StageStrip {
    StageStrip {
        way_back: None,
        ..strip
    }
}

fn folded(strip: StageStrip) -> StageStrip {
    let StageStrip {
        name,
        pills,
        way_back,
    } = strip;
    let done = pills
        .iter()
        .take_while(|pill| pill.look == StageLook::Done)
        .count();
    let most = way_back.as_ref().map_or(done, |back| done.min(back.to));
    if most < 2 {
        return StageStrip {
            name,
            pills,
            way_back,
        };
    }
    let first = StagePill {
        label: labels::loop_run::stages_done(most).into(),
        look: StageLook::Done,
    };
    let now_at = |place: usize| place + 1 - most;
    StageStrip {
        name,
        pills: std::iter::once(first)
            .chain(pills.into_iter().skip(most))
            .collect(),
        way_back: way_back.map(|back| WayBack {
            from: now_at(back.from),
            to: now_at(back.to),
            label: back.label,
        }),
    }
}

pub fn that_fits(
    whole: StageStrip,
    room: f32,
    width_of: impl Fn(&StageStrip) -> f32,
) -> StageStrip {
    if width_of(&whole) <= room {
        return whole;
    }
    let short = folded(whole);
    if width_of(&short) <= room {
        return short;
    }
    StageStrip {
        name: None,
        ..short
    }
}

pub fn stage_now(run: &LoopRun) -> Option<&RunStage> {
    let mut stages = run.stages.iter();
    stages.find(|stage| stage.state == RunStageState::Now)
}

pub fn arms_to_show(run: &LoopRun) -> Vec<&RunStageArm> {
    match run.state {
        LoopRunState::Running | LoopRunState::WaitsForYourPart if run.sent_back.is_none() => {
            stage_now(run).map_or_else(Vec::new, |stage| stage.arms.iter().collect())
        }
        LoopRunState::Done => {
            let arms = run.stages.iter().flat_map(|stage| &stage.arms);
            arms.filter(|arm| arm.state == RunStageArmState::GaveNoResult)
                .collect()
        }
        _ => Vec::new(),
    }
}

fn pill(run: &LoopRun, place: usize) -> StagePill {
    let stage = &run.stages[place];
    let said_no = run
        .sent_back
        .as_ref()
        .is_some_and(|back| back.from == place);
    StagePill {
        label: visible(&stage.name).into(),
        look: if said_no {
            StageLook::NeedsYou
        } else {
            look(run, stage)
        },
    }
}

fn look(run: &LoopRun, stage: &RunStage) -> StageLook {
    match (stage.state, &run.state) {
        (RunStageState::Done, _) => StageLook::Done,
        (RunStageState::Next, _) => StageLook::Next,
        (
            RunStageState::Now,
            LoopRunState::Stopped {
                why: LoopStopped::ArmFailed { .. },
            },
        ) => StageLook::Failed,
        (RunStageState::Now, LoopRunState::Stopped { .. }) => StageLook::NeedsYou,
        (RunStageState::Now, _) if stage.kind == RunStageKind::You => StageLook::NeedsYou,
        (RunStageState::Now, _) => StageLook::Now,
    }
}

#[cfg(test)]
mod tests {
    use StageLook::{Done, Failed, NeedsYou, Next, Now};
    use tako_testkit::{LoopMoment, sample_loop};

    use super::*;

    fn run(moment: LoopMoment) -> LoopRun {
        sample_loop(moment).run.unwrap()
    }

    fn looks(strip: &StageStrip) -> Vec<StageLook> {
        strip.pills.iter().map(|pill| pill.look).collect()
    }

    #[test]
    fn a_stage_looks_like_what_happens_in_it() {
        for (moment, expected) in [
            (LoopMoment::Running, [Done, Done, Done, Now, Next, Next]),
            (
                LoopMoment::SentBack,
                [Done, Done, Done, Now, Done, NeedsYou],
            ),
            (
                LoopMoment::SaidNoTooOften,
                [Done, Done, Done, Done, Done, NeedsYou],
            ),
            (
                LoopMoment::ArmFailed,
                [Done, Done, Done, Done, Failed, Next],
            ),
            (
                LoopMoment::YouStoppedAnArm,
                [Done, Done, Done, Done, NeedsYou, Next],
            ),
            (
                LoopMoment::Crashed,
                [Done, Done, Done, NeedsYou, Next, Next],
            ),
            (LoopMoment::NoResult, [Done; 6]),
        ] {
            assert_eq!(looks(&strip(&run(moment), None)), expected, "{moment:?}");
        }
        assert_eq!(
            looks(&strip(&run(LoopMoment::AtAGate), None)),
            [Done, NeedsYou, Next]
        );
    }

    #[test]
    fn done_stages_fold_into_one() {
        let task = sample_loop(LoopMoment::Running);
        let whole = strip(task.run.as_ref().unwrap(), task.plan.as_ref());
        assert_eq!(whole.name.as_ref().unwrap(), "Feature loop");
        let short = folded(whole);
        assert_eq!(looks(&short), [Done, Now, Next, Next]);
        assert_eq!(short.pills[0].label, "3 done");
    }

    #[test]
    fn the_name_goes_only_when_a_fold_isnt_enough() {
        let task = sample_loop(LoopMoment::Running);
        let whole = strip(task.run.as_ref().unwrap(), task.plan.as_ref());
        let width_of = |strip: &StageStrip| {
            let name = if strip.name.is_some() { 100. } else { 0. };
            name + 100. * strip.pills.len() as f32
        };
        let shown = |room: f32| {
            let shown = that_fits(whole.clone(), room, width_of);
            (shown.name.is_some(), shown.pills.len())
        };
        assert_eq!(shown(700.), (true, 6));
        assert_eq!(shown(699.), (true, 4));
        assert_eq!(shown(499.), (false, 4));
        assert_eq!(shown(10.), (false, 4));
    }

    #[test]
    fn a_fold_keeps_the_stage_the_work_goes_back_to() {
        let short = folded(strip(&run(LoopMoment::SentBack), None));
        let back = short.way_back.unwrap();
        assert_eq!(short.pills[back.to].label, "Write");
        assert_eq!(short.pills[back.from].label, "Review");
    }

    #[test]
    fn one_done_stage_keeps_its_name() {
        let short = folded(strip(&run(LoopMoment::AtAGate), None));
        assert_eq!(short.pills[0].label, "Read");
    }

    #[test]
    fn chips_show_who_works_now_or_who_gave_no_result() {
        let names = |moment: LoopMoment| -> Vec<String> {
            let run = run(moment);
            let arms = arms_to_show(&run);
            arms.iter().map(|arm| arm.arm.0.clone()).collect()
        };
        assert_eq!(names(LoopMoment::Running), ["writer-1", "writer-2"]);
        assert_eq!(names(LoopMoment::NoResult), ["reviewer-1"]);
        for nobody in [
            LoopMoment::SentBack,
            LoopMoment::SaidNoTooOften,
            LoopMoment::AtAGate,
        ] {
            assert!(names(nobody).is_empty(), "{nobody:?}");
        }
    }
}
