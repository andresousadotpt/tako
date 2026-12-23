use gpui::{
    App, Context, Div, InteractiveElement, ParentElement, Stateful, StatefulInteractiveElement,
    Styled, div, px,
};
use tako_protocol::task::{Plan, PlanState};

use crate::labels;
use crate::parts::button::{ButtonKind, button};
use crate::parts::working::working;
use crate::plan_card::{PlanCard, frame, order};
use crate::theme::palette::Color;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

impl PlanCard {
    pub fn foot(&self, plan: &Plan, cx: &Context<PlanCard>) -> Div {
        match plan.state {
            PlanState::Writing => writing(plan, cx),
            PlanState::Stopped => self.stopped(plan, cx),
            PlanState::Waiting | PlanState::Approved => self.waiting(plan, cx),
        }
    }

    fn stopped(&self, plan: &Plan, cx: &Context<PlanCard>) -> Div {
        let has_steps = !plan.steps.is_empty();
        let way_out = if has_steps {
            self.use_steps_button(cx)
        } else {
            self.add_step_button(cx)
        };
        let try_again = self.controls.try_again.clone().map(|try_again| {
            primary("try-again", labels::task::TRY_AGAIN, cx)
                .on_click(move |event, window, cx| try_again(event, window, cx))
        });
        frame::foot(cx)
            .child(line(
                labels::task::stopped_early(plan),
                cx.palette().label,
                cx,
            ))
            .child(way_out)
            .children(try_again)
    }

    fn waiting(&self, plan: &Plan, cx: &Context<PlanCard>) -> Div {
        let palette = cx.palette();
        let (text, color) = if order::every_step_is_skipped(&plan.steps) {
            (labels::task::EVERY_STEP_IS_SKIPPED, palette.soon)
        } else if plan.steps.is_empty() && self.edit.is_none() {
            (labels::task::ADD_YOUR_OWN, palette.muted)
        } else {
            (labels::task::HOW_TO_CHANGE_THE_PLAN, palette.muted)
        };
        frame::foot(cx)
            .child(line(text.to_string(), color, cx))
            .child(self.add_step_button(cx))
            .child(
                go_button("go", order::can_go(plan), cx)
                    .py(px(5.))
                    .on_click(cx.listener(|card, _, _, cx| card.go(cx))),
            )
    }

    fn add_step_button(&self, cx: &Context<PlanCard>) -> Stateful<Div> {
        secondary("add-step", labels::task::ADD_A_STEP, cx)
            .on_click(cx.listener(|card, _, window, cx| card.add_step(window, cx)))
    }

    fn use_steps_button(&self, cx: &Context<PlanCard>) -> Stateful<Div> {
        secondary("use-steps", labels::task::USE_THESE_STEPS, cx)
            .on_click(cx.listener(|card, _, _, cx| card.use_steps(cx)))
    }
}

pub fn go_button(id: &'static str, is_on: bool, cx: &App) -> Stateful<Div> {
    let kind = if is_on {
        ButtonKind::Primary
    } else {
        ButtonKind::Disabled
    };
    button(id, labels::task::GO, kind, cx)
        .debug_selector(move || id.to_string())
        .text_role(TextRole::Button, cx)
}

fn writing(plan: &Plan, cx: &App) -> Div {
    frame::foot(cx).gap(px(6.)).child(working(cx)).child(line(
        labels::task::is_writing(plan),
        cx.palette().muted,
        cx,
    ))
}

fn line(text: String, color: Color, cx: &App) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .truncate()
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(color))
        .child(text)
}

fn primary(id: &'static str, label: &'static str, cx: &App) -> Stateful<Div> {
    button(id, label, ButtonKind::Primary, cx)
        .debug_selector(move || id.to_string())
        .py(px(5.))
}

fn secondary(id: &'static str, label: &'static str, cx: &App) -> Stateful<Div> {
    button(id, label, ButtonKind::Secondary, cx)
        .debug_selector(move || id.to_string())
        .px(px(11.))
        .py(px(5.))
        .text_color(hsla(cx.palette().text))
}
