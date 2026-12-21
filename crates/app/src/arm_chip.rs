use gpui::{
    AnyElement, Context, Hsla, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};
use gpui_component::ActiveTheme;
use gpui_component::tooltip::Tooltip;
use jiff::tz::TimeZone;
use tako_protocol::arm::ArmFailed;
use tako_protocol::mode::ArmModeOutcome;
use tako_protocol::model::ArmModel;
use tako_protocol::session::{ArmState, SessionArm};

use crate::labels;
use crate::parts::repo_badge::{BadgeSize, repo_badge};
use crate::session_view::{SessionView, Target};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

pub fn chip_id(arm: &SessionArm) -> String {
    format!("arm-chip-{}", arm.arm)
}

pub fn cancel_id(arm: &SessionArm) -> String {
    format!("cancel-{}", arm.arm)
}

pub fn stop_id(arm: &SessionArm) -> String {
    format!("stop-{}", arm.arm)
}

pub fn attach_id(arm: &SessionArm) -> String {
    format!("attach-{}", arm.arm)
}

pub fn copied_id(arm: &SessionArm) -> String {
    format!("attach-copied-{}", arm.arm)
}

pub fn prompt_dot_id(arm: &SessionArm) -> String {
    format!("prompt-dot-{}", arm.arm)
}

pub fn paused_id(arm: &SessionArm) -> String {
    format!("paused-{}", arm.arm)
}

pub fn mode_id(arm: &SessionArm) -> String {
    format!("chip-mode-{}", arm.arm)
}

pub fn model_id(arm: &SessionArm) -> String {
    format!("chip-model-{}", arm.arm)
}

pub struct ChipState<'a> {
    pub failure: Option<&'a ArmFailed>,
    pub mode_outcome: Option<&'a ArmModeOutcome>,
    pub selected: bool,
    pub asking: bool,
    pub stopping: bool,
    pub can_attach: bool,
    pub copied: bool,
}

pub fn render(arm: &SessionArm, chip_state: ChipState, cx: &Context<SessionView>) -> AnyElement {
    let ChipState {
        failure,
        mode_outcome,
        selected,
        asking,
        stopping,
        can_attach,
        copied,
    } = chip_state;
    let attached = arm.state == ArmState::Attached;
    let target = Target::Arm(arm.arm.clone());
    let id = chip_id(arm);
    let selector = id.clone();
    chip(id, selected, cx)
        .debug_selector(move || selector)
        .on_click(cx.listener(move |view, _, _, cx| view.pick(target.clone(), cx)))
        .child(dot(dot_color(arm, failure, cx)))
        .child(
            div()
                .text_color(hsla(cx.palette().text))
                .child(arm.arm.to_string()),
        )
        .child(repo_badge(&arm.repo.0, BadgeSize::Small, cx))
        .child(state(arm, failure, stopping, cx))
        .children(arm.model.as_ref().map(|model| model_label(arm, model, cx)))
        .children(labels::mode_note(arm, mode_outcome).map(|note| mode_note(arm, note, cx)))
        .children(asking.then(|| prompt_dot(arm, cx)))
        .children(arm.in_turn.then(|| cancel_button(arm, cx)))
        .children(can_stop(arm, stopping).then(|| stop_button(arm, cx)))
        .children((!attached).then(|| attach_button(arm, can_attach, cx)))
        .children((copied && !attached).then(|| copied_note(arm, cx)))
        .into_any_element()
}

pub fn new_arm(selected: bool, cx: &Context<SessionView>) -> AnyElement {
    chip("new-arm-chip".to_string(), selected, cx)
        .debug_selector(|| "new-arm-chip".to_string())
        .on_click(cx.listener(|view, _, _, cx| view.pick(Target::NewArm, cx)))
        .child(labels::NEW_ARM)
        .into_any_element()
}

fn chip(id: String, selected: bool, cx: &Context<SessionView>) -> gpui::Stateful<gpui::Div> {
    let palette = cx.palette();
    let hover = hsla(palette.fill);
    let border = if selected {
        palette.active
    } else {
        palette.border
    };
    div()
        .id(gpui::SharedString::from(id))
        .flex()
        .items_center()
        .gap_1p5()
        .h(px(23.))
        .px_2()
        .rounded_full()
        .border_1()
        .border_color(hsla(border))
        .bg(hsla(palette.background))
        .text_color(hsla(palette.text_soft))
        .text_role(TextRole::Detail, cx)
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
}

fn state(
    arm: &SessionArm,
    failure: Option<&ArmFailed>,
    stopping: bool,
    cx: &Context<SessionView>,
) -> AnyElement {
    let text = div()
        .text_color(cx.theme().muted_foreground)
        .child(labels::chip_state(
            arm,
            failure,
            stopping,
            &TimeZone::system(),
        ));
    if labels::shown_pause(arm, failure).is_some() {
        let selector = paused_id(arm);
        text.debug_selector(move || selector).into_any_element()
    } else {
        text.into_any_element()
    }
}

fn mode_note(arm: &SessionArm, note: String, cx: &Context<SessionView>) -> impl IntoElement {
    let selector = mode_id(arm);
    div()
        .debug_selector(move || selector)
        .text_role(TextRole::Detail, cx)
        .text_color(cx.theme().muted_foreground)
        .child(note)
}

fn model_label(arm: &SessionArm, model: &ArmModel, cx: &Context<SessionView>) -> impl IntoElement {
    let id = model_id(arm);
    let selector = id.clone();
    let label = div()
        .id(gpui::SharedString::from(id))
        .debug_selector(move || selector)
        .text_role(TextRole::Detail, cx)
        .text_color(cx.theme().muted_foreground)
        .child(labels::model_label(model));
    match model.reason.clone() {
        Some(reason) => {
            label.tooltip(move |window, cx| Tooltip::new(reason.clone()).build(window, cx))
        }
        None => label,
    }
}

fn dot(color: Hsla) -> impl IntoElement {
    div().flex_none().size(px(7.)).rounded_full().bg(color)
}

fn prompt_dot(arm: &SessionArm, cx: &Context<SessionView>) -> impl IntoElement {
    let selector = prompt_dot_id(arm);
    div()
        .debug_selector(move || selector)
        .child(dot(cx.theme().warning))
}

fn dot_color(arm: &SessionArm, failure: Option<&ArmFailed>, cx: &Context<SessionView>) -> Hsla {
    let palette = cx.palette();
    let color = match arm.state {
        _ if failure.is_some() => palette.error,
        ArmState::Running if arm.paused.is_some() => palette.soon,
        ArmState::Running if arm.in_turn => palette.active,
        ArmState::Running => palette.success,
        ArmState::Attached | ArmState::Stopped => palette.faint,
    };
    hsla(color)
}

fn can_stop(arm: &SessionArm, stopping: bool) -> bool {
    arm.state == ArmState::Running && !stopping
}

fn cancel_button(arm: &SessionArm, cx: &Context<SessionView>) -> impl IntoElement {
    let canceling = arm.arm.clone();
    chip_action(cancel_id(arm), labels::CANCEL, cx).on_click(cx.listener(move |view, _, _, cx| {
        cx.stop_propagation();
        view.cancel(canceling.clone(), cx);
    }))
}

fn stop_button(arm: &SessionArm, cx: &Context<SessionView>) -> impl IntoElement {
    let stopping = arm.arm.clone();
    chip_action(stop_id(arm), labels::STOP, cx).on_click(cx.listener(move |view, _, _, cx| {
        cx.stop_propagation();
        view.stop_arm(stopping.clone(), cx);
    }))
}

fn attach_button(arm: &SessionArm, can_attach: bool, cx: &Context<SessionView>) -> AnyElement {
    let button = chip_action(attach_id(arm), labels::ATTACH, cx);
    if !can_attach {
        return button
            .text_color(cx.theme().muted_foreground)
            .tooltip(|window, cx| Tooltip::new(labels::CANT_ATTACH).build(window, cx))
            .on_click(|_, _, cx| cx.stop_propagation())
            .into_any_element();
    }
    let attaching = arm.arm.clone();
    button
        .on_click(cx.listener(move |view, _, _, cx| {
            cx.stop_propagation();
            view.attach(attaching.clone(), cx);
        }))
        .into_any_element()
}

fn copied_note(arm: &SessionArm, cx: &Context<SessionView>) -> impl IntoElement {
    let selector = copied_id(arm);
    div()
        .debug_selector(move || selector)
        .text_role(TextRole::Detail, cx)
        .text_color(cx.theme().muted_foreground)
        .child(labels::ATTACH_COPIED)
}

fn chip_action(
    id: String,
    label: &'static str,
    cx: &Context<SessionView>,
) -> gpui::Stateful<gpui::Div> {
    let selector = id.clone();
    div()
        .id(gpui::SharedString::from(id))
        .debug_selector(move || selector)
        .px_2()
        .rounded(px(999.))
        .text_role(TextRole::Detail, cx)
        .bg(cx.theme().background)
        .border_1()
        .border_color(cx.theme().border)
        .child(label)
}
