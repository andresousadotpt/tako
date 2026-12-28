use gpui::{App, Div, InteractiveElement, ParentElement, Styled, div, px};
use tako_app::live_sessions::LiveSession;
use tako_protocol::activity::{ActivityRow, TurnState};
use tako_protocol::arm::ArmId;
use tako_protocol::task::StepState;

use crate::labels::activity as texts;
use crate::parts::step_mark::{StepMark, step_mark};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const TEST_STAGE: &str = "Test";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepsDone {
    pub steps: usize,
    pub testers_words: Option<String>,
}

impl StepsDone {
    pub fn of(live: &LiveSession) -> Option<StepsDone> {
        Some(StepsDone {
            steps: count_if_all_are_done(live)?,
            testers_words: testers_words(live),
        })
    }

    pub fn render(self, cx: &App) -> Div {
        let palette = cx.palette();
        let no_tests = || texts::NO_ARM_RAN_THE_TESTS.to_string();
        let line = |text: String, color| {
            div()
                .text_role(TextRole::Body, cx)
                .text_color(hsla(color))
                .child(text)
        };
        div()
            .debug_selector(|| "steps-done".to_string())
            .flex()
            .gap(px(10.))
            .pb(px(18.))
            .child(div().pt(px(3.)).child(step_mark(StepMark::Done, cx)))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .min_w_0()
                    .child(line(texts::all_steps_done(self.steps), palette.text))
                    .child(line(
                        self.testers_words.unwrap_or_else(no_tests),
                        palette.muted,
                    )),
            )
    }
}

fn count_if_all_are_done(live: &LiveSession) -> Option<usize> {
    let plan = live.info().task.as_ref()?.plan.as_ref()?;
    let kept = plan.steps.iter();
    let kept: Vec<_> = kept
        .filter(|step| step.state != StepState::Skipped)
        .collect();
    let are_done = kept.iter().all(|step| step.state == StepState::Done);
    (are_done && !kept.is_empty()).then_some(kept.len())
}

fn testers_words(live: &LiveSession) -> Option<String> {
    let run = live.info().task.as_ref()?.run.as_ref()?;
    let test_stages = run.stages.iter().filter(|stage| stage.name == TEST_STAGE);
    let testers: Vec<&ArmId> = test_stages
        .flat_map(|stage| &stage.arms)
        .map(|listed| &listed.arm)
        .collect();
    let task = live.info().task.as_ref()?;
    let newest_first = live.activity().rev();
    newest_first
        .filter(|row| testers.contains(&&row.arm) && !task.hides(&row.arm))
        .find_map(last_words)
}

fn last_words(row: &ActivityRow) -> Option<String> {
    match &row.state {
        TurnState::Ended(turn) => turn.says.as_ref().map(|says| texts::says(&row.name, says)),
        TurnState::Works { .. } => None,
    }
}
