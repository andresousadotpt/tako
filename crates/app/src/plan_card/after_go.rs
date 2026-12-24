use gpui::{AnyElement, App, Context, Div, IntoElement, ParentElement, Styled, Window, div, px};
use tako_protocol::task::{PlanState, Step, StepId, StepState, Task};

use crate::labels;
use crate::parts::repo_badge::BadgeSize;
use crate::parts::step_mark::{StepMark, step_mark};
use crate::plan_card::PlanCard;
use crate::plan_card::edit::step_badge;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

pub fn steps(rows: Vec<AnyElement>) -> Div {
    div().flex().flex_col().py_2().children(rows)
}

impl PlanCard {
    pub fn step_after_go(
        &self,
        number: usize,
        step: &Step,
        window: &Window,
        cx: &Context<PlanCard>,
    ) -> AnyElement {
        let mark = mark_of(step, self.task(cx));
        if step.state.has_started() {
            return row(step, step_mark(mark, cx), mark, false, cx).into_any_element();
        }
        let is_highlighted = self.is_highlighted(&step.step, window, cx);
        let shows_the_handle = is_highlighted || self.is_dragged(&step.step, cx);
        let start = if shows_the_handle {
            self.handle(number, step, PlanState::Approved, cx)
                .into_any_element()
        } else {
            step_mark(mark, cx).into_any_element()
        };
        let row = row(step, start, mark, is_highlighted, cx);
        let row = if step.state == StepState::Skipped {
            row.child(self.end_of_row(step, is_highlighted, cx))
        } else if is_highlighted {
            row.child(self.skip_button(labels::task::SKIP, step, cx))
        } else {
            row
        };
        self.with_actions(row, step, cx).into_any_element()
    }
}

fn row(
    step: &Step,
    start: impl IntoElement,
    mark: StepMark,
    is_highlighted: bool,
    cx: &App,
) -> Div {
    let palette = cx.palette();
    let text = div()
        .flex_1()
        .min_w_0()
        .truncate()
        .child(labels::task::step_text(step));
    let text = match mark {
        StepMark::Running => text
            .text_role(TextRole::Label, cx)
            .text_color(hsla(palette.text)),
        StepMark::Skipped => text
            .text_role(TextRole::Body, cx)
            .line_through()
            .text_color(hsla(palette.muted)),
        _ if is_highlighted => text
            .text_role(TextRole::Body, cx)
            .text_color(hsla(palette.text)),
        _ => text
            .text_role(TextRole::Body, cx)
            .text_color(hsla(palette.muted)),
    };
    let row = div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(10.))
        .h_6()
        .mx(px(6.))
        .px_2()
        .rounded(px(5.))
        .child(
            div()
                .flex()
                .flex_none()
                .justify_center()
                .w(px(10.))
                .child(start),
        )
        .child(step_badge(step.repo.as_ref(), BadgeSize::Small, cx))
        .child(text);
    if is_highlighted {
        row.bg(hsla(palette.fill))
    } else {
        row
    }
}

fn mark_of(step: &Step, task: Option<&Task>) -> StepMark {
    match step.state {
        StepState::Done if has_an_open_compare(&step.step, task) => StepMark::DoneWithACompare,
        StepState::Done => StepMark::Done,
        StepState::Running => StepMark::Running,
        StepState::Waiting => StepMark::Waiting,
        StepState::Skipped => StepMark::Skipped,
    }
}

fn has_an_open_compare(step: &StepId, task: Option<&Task>) -> bool {
    task.is_some_and(|task| {
        task.compares
            .iter()
            .any(|listed| listed.is_open() && listed.step.as_ref() == Some(step))
    })
}

#[cfg(test)]
mod tests {
    use tako_testkit::sample_task;

    use super::*;

    fn marks(task: &Task) -> Vec<StepMark> {
        let steps = &task.plan.as_ref().unwrap().steps;
        steps.iter().map(|step| mark_of(step, Some(task))).collect()
    }

    #[test]
    fn a_step_shows_where_it_is() {
        assert_eq!(
            marks(&sample_task("plan-running")),
            [
                StepMark::Done,
                StepMark::Done,
                StepMark::Running,
                StepMark::Waiting,
            ]
        );
    }

    #[test]
    fn a_done_step_is_a_dot_while_its_compare_is_open() {
        let mut task = sample_task("compare-open");
        assert_eq!(marks(&task)[2], StepMark::DoneWithACompare);
        task.compares.clear();
        assert_eq!(marks(&task)[2], StepMark::Done);
    }
}
