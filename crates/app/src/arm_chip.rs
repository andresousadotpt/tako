use gpui::{
    AnyElement, App, Div, Hsla, InteractiveElement, IntoElement, ParentElement, SharedString,
    Stateful, StatefulInteractiveElement, Styled, WeakEntity, div, px,
};
use tako_protocol::arm::ArmId;
use tako_protocol::session::{ArmState, SessionArm};
use tako_protocol::trust::ArmConfig;

use crate::arm_card::{self, CardBounds};
use crate::labels;
use crate::open_in_terminal::labels::IN_ITS_CLI;
use crate::parts::button::NamedButton;
use crate::parts::context_ring::context_ring;
use crate::parts::repo_badge::{BadgeSize, badge_unless_scratch};
use crate::session_view::{SessionView, Target};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

pub fn chip_id(arm: &SessionArm) -> String {
    format!("arm-chip-{}", arm.arm)
}

pub fn prompt_dot_id(arm: &SessionArm) -> String {
    format!("prompt-dot-{}", arm.arm)
}

pub fn waits_for_id(arm: &SessionArm) -> String {
    format!("waits-for-{}", arm.arm)
}

pub fn no_decisions_id(arm: &SessionArm) -> String {
    format!("no-decisions-{}", arm.arm)
}

pub fn config_off_id(arm: &SessionArm) -> String {
    format!("config-off-{}", arm.arm)
}

#[derive(Clone)]
pub struct ChipState {
    pub agent: String,
    pub mode_note: Option<String>,
    pub model: Option<String>,
    pub handed_over_no_decisions: bool,
    pub selected: bool,
    pub asking: bool,
    pub stopping: bool,
    pub starting: bool,
    pub asks_for_trust: bool,
    pub can_attach: bool,
    pub in_the_terminal_tab: bool,
    pub card_open: bool,
    pub bounds: CardBounds,
}

pub fn render(
    arm: &SessionArm,
    state: ChipState,
    view: WeakEntity<SessionView>,
    cx: &App,
) -> AnyElement {
    let card = state
        .card_open
        .then(|| arm_card::overlay(arm, &state, view.clone(), cx))
        .flatten();
    arm_chip(arm, &state, view, cx)
        .child(arm_card::chip_probe(arm.arm.clone(), state.bounds.clone()))
        .children(card)
        .into_any_element()
}

pub fn new_arm(selected: bool, view: WeakEntity<SessionView>, cx: &App) -> AnyElement {
    chip("new-arm-chip".to_string(), selected, cx)
        .button_named(labels::NEW_ARM)
        .debug_selector(|| "new-arm-chip".to_string())
        .on_click(move |_, _, cx| {
            view.update(cx, |view, cx| view.pick(Target::NewArm, cx))
                .ok();
        })
        .child(labels::NEW_ARM)
        .into_any_element()
}

fn arm_chip(
    arm: &SessionArm,
    state: &ChipState,
    view: WeakEntity<SessionView>,
    cx: &App,
) -> Stateful<Div> {
    let picking = arm.arm.clone();
    let id = chip_id(arm);
    let selector = id.clone();
    chip(id, state.selected, cx)
        .button_named(arm.arm.to_string())
        .aria_selected(state.selected)
        .relative()
        .debug_selector(move || selector)
        .on_click(move |_, _, cx| {
            view.update(cx, |view, cx| view.pick_and_open_card(picking.clone(), cx))
                .ok();
        })
        .child(dot(dot_color(arm, state, cx)))
        .child(
            div()
                .text_color(hsla(cx.palette().text))
                .child(arm.arm.to_string()),
        )
        .children(badge_unless_scratch(&arm.repo.0, BadgeSize::Small, cx))
        .children(
            state
                .handed_over_no_decisions
                .then(|| no_decisions(arm, cx)),
        )
        .children((arm.state == ArmState::Attached).then(|| in_its_cli(cx)))
        .children(
            arm.waits_for
                .as_ref()
                .map(|writer| waits_for(arm, writer, cx)),
        )
        .children((has_config_off(arm) && !state.asks_for_trust).then(|| config_off(arm, cx)))
        .children(context_of(arm, cx))
        .children(state.asking.then(|| prompt_dot(arm, cx)))
}

pub fn ring_id(arm: &ArmId) -> String {
    format!("context-ring-{arm}")
}

pub fn context_of(arm: &SessionArm, cx: &App) -> Option<impl IntoElement> {
    let context = arm.usage?.context?;
    let selector = ring_id(&arm.arm);
    let ring = context_ring(context.share(), cx);
    Some(div().debug_selector(move || selector).child(ring))
}

pub fn chip(id: String, selected: bool, cx: &App) -> Stateful<Div> {
    let palette = cx.palette();
    let hover = hsla(palette.fill);
    let border = if selected {
        palette.active
    } else {
        palette.border
    };
    div()
        .id(SharedString::from(id))
        .flex()
        .flex_none()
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

pub fn has_config_off(arm: &SessionArm) -> bool {
    arm.state == ArmState::Running && arm.config != ArmConfig::On
}

fn config_off(arm: &SessionArm, cx: &App) -> impl IntoElement {
    let selector = config_off_id(arm);
    div()
        .debug_selector(move || selector)
        .text_role(TextRole::Small, cx)
        .text_color(hsla(cx.palette().muted))
        .child(labels::CONFIG_OFF)
}

fn no_decisions(arm: &SessionArm, cx: &App) -> impl IntoElement {
    let selector = no_decisions_id(arm);
    div()
        .debug_selector(move || selector)
        .text_color(hsla(cx.palette().muted))
        .child(labels::loop_run::NO_DECISIONS)
}

pub fn dot(color: Hsla) -> impl IntoElement {
    div().flex_none().size(px(7.)).rounded_full().bg(color)
}

fn in_its_cli(cx: &App) -> impl IntoElement {
    div()
        .text_role(TextRole::Small, cx)
        .text_color(hsla(cx.palette().muted))
        .child(IN_ITS_CLI)
}

fn waits_for(arm: &SessionArm, writer: &ArmId, cx: &App) -> impl IntoElement {
    let selector = waits_for_id(arm);
    div()
        .debug_selector(move || selector)
        .text_color(hsla(cx.palette().muted))
        .child(labels::waits_for(writer))
}

fn prompt_dot(arm: &SessionArm, cx: &App) -> impl IntoElement {
    let selector = prompt_dot_id(arm);
    div()
        .debug_selector(move || selector)
        .child(dot(hsla(cx.palette().soon)))
}

fn dot_color(arm: &SessionArm, state: &ChipState, cx: &App) -> Hsla {
    let palette = cx.palette();
    let color = match arm.state {
        _ if state.asks_for_trust => palette.soon,
        _ if state.starting => palette.active,
        ArmState::Running if arm.waits_for_fetch => palette.active,
        ArmState::Running if arm.paused.is_some() => palette.soon,
        ArmState::Running if arm.waits_for.is_some() => palette.faint,
        ArmState::Running if arm.in_turn => palette.active,
        ArmState::Running => palette.success,
        ArmState::Stopped if arm.comes_back_with_a_prompt() => palette.success,
        ArmState::Failed => palette.error,
        ArmState::Attached | ArmState::Stopped => palette.faint,
    };
    hsla(color)
}
