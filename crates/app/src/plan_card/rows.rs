use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, Context, Div, FocusHandle, Hsla, InteractiveElement, IntoElement,
    ParentElement, SharedString, Stateful, StatefulInteractiveElement, Styled, Window, div, px,
};
use tako_protocol::task::{Plan, PlanState, Step, StepId, StepState};
use tako_terminal::visible;

use crate::labels;
use crate::parts::button::{NamedButton, text_button};
use crate::parts::repo_badge::BadgeSize;
use crate::plan_card::drag::{DraggedStep, Landing, drop_line};
use crate::plan_card::edit::{EditedStep, step_badge};
use crate::plan_card::order::Direction;
use crate::plan_card::{
    EditStep, KEY_CONTEXT, MoveStepDown, MoveStepUp, PlanCard, SkipOrRestoreStep,
};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const FADED: f32 = 0.4;

impl PlanCard {
    pub fn rows(
        &self,
        plan: &Plan,
        steps: &[Step],
        window: &Window,
        cx: &Context<PlanCard>,
    ) -> Vec<AnyElement> {
        let edited = self.edit.as_ref().map(|edit| (edit, &edit.edited));
        let landing = self.landing(steps, cx);
        let mut rows = Vec::new();
        if let Some(Landing::First) = landing {
            rows.push(drop_line(cx));
        }
        if let Some((edit, EditedStep::New { after: None })) = edited {
            rows.push(self.edit_row(edit, cx));
        }
        for (place, step) in steps.iter().enumerate() {
            match edited {
                Some((edit, EditedStep::InThePlan(id))) if *id == step.step => {
                    rows.push(self.edit_row(edit, cx));
                }
                _ => rows.push(self.row(place + 1, step, plan, window, cx)),
            }
            if let Some((edit, EditedStep::New { after: Some(after) })) = edited
                && *after == step.step
            {
                rows.push(self.edit_row(edit, cx));
            }
            if let Some(Landing::After(after)) = &landing
                && *after == step.step
            {
                rows.push(drop_line(cx));
            }
        }
        rows
    }

    fn row(
        &self,
        number: usize,
        step: &Step,
        plan: &Plan,
        window: &Window,
        cx: &Context<PlanCard>,
    ) -> AnyElement {
        match plan.state {
            PlanState::Writing | PlanState::Stopped => written_step(number, step, cx),
            PlanState::Waiting => self.step_row(number, step, window, cx),
            PlanState::Approved => self.step_after_go(number, step, window, cx),
        }
    }

    fn step_row(
        &self,
        number: usize,
        step: &Step,
        window: &Window,
        cx: &Context<PlanCard>,
    ) -> AnyElement {
        let is_highlighted = self.is_highlighted(&step.step, window, cx);
        let row = row_shape()
            .when(is_highlighted, |row| row.bg(hsla(cx.palette().subtle)))
            .child(self.handle(number, step, PlanState::Waiting, cx))
            .children(step_content(number, step, cx))
            .child(self.end_of_row(step, is_highlighted, cx));
        self.with_actions(row, step, cx).into_any_element()
    }

    pub fn is_highlighted(&self, step: &StepId, window: &Window, cx: &App) -> bool {
        let has_focus = |focus: &FocusHandle| focus.is_focused(window);
        self.dragging(cx).is_none()
            && (self.hovered.as_ref() == Some(step) || self.focus.get(step).is_some_and(has_focus))
    }

    pub fn with_actions(&self, row: Div, step: &Step, cx: &Context<PlanCard>) -> Stateful<Div> {
        let id = || step.step.clone();
        let (hovered, over, target) = (id(), id(), id());
        let (up, down, skipped) = (id(), id(), id());
        let (clicked, edited) = (step.clone(), step.clone());
        let selector = format!("step-{}", step.step.0);
        row.id(SharedString::from(selector.clone()))
            .button_named(visible(&step.text))
            .debug_selector(move || selector)
            .key_context(KEY_CONTEXT)
            .when(self.is_dragged(&step.step, cx), |row| row.opacity(FADED))
            .when_some(self.focus.get(&step.step), |row, focus| {
                row.track_focus(focus)
            })
            .cursor_pointer()
            .on_hover(
                cx.listener(move |card, is_over: &bool, _, cx| card.hover(&hovered, *is_over, cx)),
            )
            .on_click(cx.listener(move |card, _, window, cx| card.edit_step(&clicked, window, cx)))
            .on_drag_move(
                cx.listener(move |card, event, _, cx| card.dragged_over(&over, event, cx)),
            )
            .on_drop(cx.listener(move |card, dragged: &DraggedStep, _, cx| {
                card.drop_step(&dragged.step.step, &target, cx)
            }))
            .on_action(cx.listener(move |card, _: &MoveStepUp, _, cx| {
                card.move_one_place(&up, Direction::Up, cx)
            }))
            .on_action(cx.listener(move |card, _: &MoveStepDown, _, cx| {
                card.move_one_place(&down, Direction::Down, cx)
            }))
            .on_action(cx.listener(move |card, _: &EditStep, window, cx| {
                card.edit_step(&edited, window, cx)
            }))
            .on_action(cx.listener(move |card, _: &SkipOrRestoreStep, _, cx| {
                card.skip_or_restore(&skipped, cx)
            }))
    }

    fn hover(&mut self, step: &StepId, is_over: bool, cx: &mut Context<PlanCard>) {
        if is_over {
            self.hovered = Some(step.clone());
        } else if self.hovered.as_ref() == Some(step) {
            self.hovered = None;
        }
        cx.notify();
    }

    pub fn end_of_row(
        &self,
        step: &Step,
        is_highlighted: bool,
        cx: &Context<PlanCard>,
    ) -> impl IntoElement {
        let muted = hsla(cx.palette().muted);
        let is_skipped = step.state == StepState::Skipped;
        let note = if is_skipped {
            labels::task::SKIPPED_BY_YOU
        } else {
            labels::task::step_note(step)
        };
        let button = match (is_skipped, is_highlighted) {
            (true, _) => Some(labels::task::UNDO),
            (false, true) => Some(labels::task::SKIP),
            (false, false) => None,
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(10.))
            .child(
                div()
                    .text_role(TextRole::Small, cx)
                    .text_color(muted)
                    .child(note),
            )
            .children(button.map(|label| self.skip_button(label, step, cx)))
    }

    pub fn skip_button(
        &self,
        label: &'static str,
        step: &Step,
        cx: &Context<PlanCard>,
    ) -> impl IntoElement {
        let id = format!("skip-{}", step.step.0);
        let selector = id.clone();
        let stays_on_screen = step.state == StepState::Skipped;
        let step = step.step.clone();
        div()
            .id(SharedString::from(id))
            .debug_selector(move || selector)
            .cursor_pointer()
            .button_named(label)
            .when(stays_on_screen, |undo| text_button(undo, label, cx))
            .text_role(TextRole::Button, cx)
            .text_color(hsla(cx.palette().tako_blue_text))
            .child(label)
            .on_click(cx.listener(move |card, _, _, cx| {
                cx.stop_propagation();
                card.skip_or_restore(&step, cx)
            }))
    }
}

pub fn no_steps(plan: &Plan, cx: &App) -> AnyElement {
    div()
        .debug_selector(|| "no-steps".to_string())
        .px(px(14.))
        .py(px(10.))
        .text_role(TextRole::Body, cx)
        .text_color(hsla(cx.palette().text))
        .child(labels::task::runs_without_steps(plan))
        .into_any_element()
}

fn written_step(number: usize, step: &Step, cx: &App) -> AnyElement {
    row_shape()
        .child(div().flex_none().w_6())
        .children(step_content(number, step, cx))
        .child(note(labels::task::step_note(step), cx))
        .into_any_element()
}

fn note(text: &'static str, cx: &App) -> Div {
    div()
        .flex_none()
        .text_role(TextRole::Small, cx)
        .text_color(hsla(cx.palette().muted))
        .child(text)
}

fn row_shape() -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(10.))
        .h(px(36.))
        .pl(px(10.))
        .pr(px(14.))
}

fn step_content(number: usize, step: &Step, cx: &App) -> [AnyElement; 3] {
    let palette = cx.palette();
    let is_skipped = step.state == StepState::Skipped;
    let text = div()
        .flex_1()
        .min_w_0()
        .truncate()
        .text_role(TextRole::Body, cx)
        .child(labels::task::step_text(step));
    [
        number_of(number, hsla(palette.muted), cx).into_any_element(),
        step_badge(step.repo.as_ref(), BadgeSize::Medium, cx).into_any_element(),
        if is_skipped {
            text.line_through().text_color(hsla(palette.muted))
        } else {
            text.text_color(hsla(palette.text))
        }
        .into_any_element(),
    ]
}

fn number_of(number: usize, color: Hsla, cx: &App) -> Div {
    div()
        .flex_none()
        .text_role(TextRole::Mono, cx)
        .text_color(color)
        .child(number.to_string())
}
