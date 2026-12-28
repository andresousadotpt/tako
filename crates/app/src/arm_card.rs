use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Anchor, AnyElement, App, Bounds, Context, Div, InteractiveElement, IntoElement, MouseMoveEvent,
    ParentElement, Pixels, Point, SharedString, Stateful, StatefulInteractiveElement, Styled, Task,
    WeakEntity, anchored, canvas, deferred, div, point, px,
};
use gpui_component::tooltip::Tooltip;
use jiff::tz::TimeZone;
use tako_protocol::arm::ArmId;
use tako_protocol::session::{ArmState, SessionArm};
use tako_protocol::usage::ArmUsage;

use crate::arm_chip::ChipState;
use crate::labels;
use crate::open_in_terminal::labels::{
    SHOW_THE_TERMINAL, open_in_a_terminal_outside_tako, open_in_the_terminal_tab,
};
use crate::parts::button::{ButtonKind, button};
use crate::parts::context_card::{card_frame, card_heading, small_note, usage_rows};
use crate::session_view::SessionView;
use crate::theme::TakoTheme;
use crate::theme::hsla;
use crate::theme::type_scale::{TextRole, TextRoleExt};

pub const CARD_DELAY: Duration = Duration::from_millis(300);
const CARD_GAP: f32 = 4.0;
const WINDOW_MARGIN: f32 = 8.0;
const CARD_PRIORITY: usize = 100;

pub fn card_id(arm: &SessionArm) -> String {
    format!("arm-card-{}", arm.arm)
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

pub fn show_the_terminal_id(arm: &SessionArm) -> String {
    format!("show-the-terminal-{}", arm.arm)
}

pub fn paused_id(arm: &SessionArm) -> String {
    format!("paused-{}", arm.arm)
}

pub fn mode_id(arm: &SessionArm) -> String {
    format!("chip-mode-{}", arm.arm)
}

pub fn no_decisions_note_id(arm: &SessionArm) -> String {
    format!("no-decisions-note-{}", arm.arm)
}

pub fn usage_id(arm: &SessionArm) -> String {
    format!("usage-{}", arm.arm)
}

pub fn model_id(arm: &SessionArm) -> String {
    format!("chip-model-{}", arm.arm)
}

#[derive(Default)]
pub struct Shapes {
    chips: BTreeMap<ArmId, Bounds<Pixels>>,
    card: Option<Bounds<Pixels>>,
}

pub type CardBounds = Rc<RefCell<Shapes>>;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Pointer {
    Chip(ArmId),
    Card,
}

#[derive(Default)]
pub struct CardState {
    open: Option<ArmId>,
    pointer: Option<Pointer>,
    timer: Option<Task<()>>,
    bounds: CardBounds,
}

impl CardState {
    pub fn is_open(&self, arm: &ArmId) -> bool {
        self.open.as_ref() == Some(arm)
    }

    pub fn bounds(&self) -> CardBounds {
        self.bounds.clone()
    }

    pub fn set_open(&mut self, open: Option<ArmId>) {
        self.timer = None;
        if open.is_none() {
            self.bounds.borrow_mut().card = None;
        }
        self.open = open;
    }

    pub fn pointer_moved(&mut self, position: Point<Pixels>, cx: &mut Context<SessionView>) {
        let pointer = self.pointer_at(position);
        if pointer == self.pointer {
            return;
        }
        self.pointer = pointer.clone();
        match pointer {
            Some(Pointer::Chip(arm)) => self.set_open_later(Some(arm), cx),
            Some(Pointer::Card) => self.timer = None,
            None if self.open.is_some() => self.set_open_later(None, cx),
            None => self.timer = None,
        }
    }

    fn pointer_at(&self, position: Point<Pixels>) -> Option<Pointer> {
        let shapes = self.bounds.borrow();
        let on_card =
            self.open.is_some() && shapes.card.is_some_and(|card| card.contains(&position));
        if on_card {
            return Some(Pointer::Card);
        }
        shapes
            .chips
            .iter()
            .find(|(_, chip)| chip.contains(&position))
            .map(|(arm, _)| Pointer::Chip(arm.clone()))
    }

    fn set_open_later(&mut self, open: Option<ArmId>, cx: &mut Context<SessionView>) {
        self.timer = Some(cx.spawn(async move |view, cx| {
            cx.background_executor().timer(CARD_DELAY).await;
            view.update(cx, |view, cx| view.set_card(open, cx)).ok();
        }));
    }
}

pub fn pointer_watch(view: WeakEntity<SessionView>) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |_, _, window, _| {
            let view = view.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, _, _, cx| {
                view.update(cx, |view, cx| view.pointer_moved(event.position, cx))
                    .ok();
            });
        },
    )
    .absolute()
    .size_0()
}

pub fn chip_probe(arm: ArmId, bounds: CardBounds) -> impl IntoElement {
    probe(move |chip| bounds.borrow_mut().chips.insert(arm.clone(), chip))
}

fn card_probe(bounds: CardBounds) -> impl IntoElement {
    probe(move |card| bounds.borrow_mut().card.replace(card))
}

fn probe(record: impl Fn(Bounds<Pixels>) -> Option<Bounds<Pixels>> + 'static) -> impl IntoElement {
    canvas(
        move |bounds, window, _| {
            if record(bounds) != Some(bounds) {
                window.request_animation_frame();
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

pub fn overlay(
    arm: &SessionArm,
    state: &ChipState,
    view: WeakEntity<SessionView>,
    cx: &App,
) -> Option<impl IntoElement> {
    let chip = *state.bounds.borrow().chips.get(&arm.arm)?;
    let card = arm_card(arm, state, view, cx).child(card_probe(state.bounds.clone()));
    Some(
        deferred(
            anchored()
                .attach(chip, Anchor::BottomLeft)
                .anchor(Anchor::TopLeft)
                .offset(point(px(0.), px(CARD_GAP)))
                .snap_to_window_with_margin(px(WINDOW_MARGIN))
                .child(card),
        )
        .with_priority(CARD_PRIORITY),
    )
}

fn arm_card(
    arm: &SessionArm,
    state: &ChipState,
    view: WeakEntity<SessionView>,
    cx: &App,
) -> Stateful<Div> {
    let attached = arm.state == ArmState::Attached;
    let shows_a_terminal = attached && state.in_the_terminal_tab;
    let has_buttons = !attached || shows_a_terminal;
    let selector = card_id(arm);
    card_frame(cx)
        .id(SharedString::from(card_id(arm)))
        .relative()
        .debug_selector(move || selector)
        .occlude()
        .child(card_heading(
            arm.arm.to_string(),
            model_line(arm, state, cx),
            cx,
        ))
        .child(state_line(arm, state, cx))
        .children(state.mode_note.clone().map(|note| mode_note(arm, note, cx)))
        .children(
            state
                .handed_over_no_decisions
                .then(|| no_decisions_note(arm, cx)),
        )
        .children(arm.usage.map(|usage| usage_of(arm, usage, cx)))
        .children(has_buttons.then(|| {
            div()
                .flex()
                .flex_wrap()
                .gap_2()
                .children(arm.in_turn.then(|| cancel_button(arm, view.clone(), cx)))
                .children(can_stop(arm, state.stopping).then(|| stop_button(arm, view.clone(), cx)))
                .children(
                    (!attached).then(|| attach_button(arm, state.can_attach, view.clone(), cx)),
                )
                .children(shows_a_terminal.then(|| show_the_terminal_button(arm, view, cx)))
        }))
}

fn model_line(arm: &SessionArm, state: &ChipState, cx: &App) -> AnyElement {
    let (Some(model), Some(label)) = (arm.model.as_ref(), state.model.clone()) else {
        return div().into_any_element();
    };
    let id = model_id(arm);
    let selector = id.clone();
    let line = small_note(label, cx.palette().muted, cx)
        .id(SharedString::from(id))
        .debug_selector(move || selector);
    match model.reason.clone() {
        Some(reason) => line
            .tooltip(move |window, cx| Tooltip::new(reason.clone()).build(window, cx))
            .into_any_element(),
        None => line.into_any_element(),
    }
}

fn state_line(arm: &SessionArm, state: &ChipState, cx: &App) -> AnyElement {
    let palette = cx.palette();
    let color = if arm.state == ArmState::Failed && !state.starting {
        palette.error
    } else {
        palette.label
    };
    let line = div()
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(color))
        .child(state_text(arm, state));
    if labels::shown_pause(arm).is_some() {
        let selector = paused_id(arm);
        line.debug_selector(move || selector).into_any_element()
    } else {
        line.into_any_element()
    }
}

fn state_text(arm: &SessionArm, state: &ChipState) -> String {
    if state.starting {
        return labels::STARTING_AGAIN.to_string();
    }
    match arm.state {
        ArmState::Attached if state.in_the_terminal_tab => open_in_the_terminal_tab(&state.agent),
        ArmState::Attached => open_in_a_terminal_outside_tako(&state.agent),
        _ => labels::chip_state(arm, state.stopping, &state.agent, &TimeZone::system()),
    }
}

fn usage_of(arm: &SessionArm, usage: ArmUsage, cx: &App) -> impl IntoElement {
    let selector = usage_id(arm);
    div()
        .debug_selector(move || selector)
        .flex()
        .flex_col()
        .gap(px(10.))
        .children(usage_rows(labels::usage::of_an_arm(usage), cx))
}

fn mode_note(arm: &SessionArm, note: String, cx: &App) -> impl IntoElement {
    let selector = mode_id(arm);
    small_note(note, cx.palette().muted, cx).debug_selector(move || selector)
}

fn no_decisions_note(arm: &SessionArm, cx: &App) -> impl IntoElement {
    let selector = no_decisions_note_id(arm);
    let note = labels::loop_run::HANDED_OVER_NO_DECISIONS;
    small_note(note.to_string(), cx.palette().muted, cx).debug_selector(move || selector)
}

fn can_stop(arm: &SessionArm, stopping: bool) -> bool {
    matches!(arm.state, ArmState::Running | ArmState::Failed) && !stopping
}

fn cancel_button(arm: &SessionArm, view: WeakEntity<SessionView>, cx: &App) -> impl IntoElement {
    let canceling = arm.arm.clone();
    card_button(cancel_id(arm), labels::CANCEL, ButtonKind::Secondary, cx).on_click(
        move |_, _, cx| {
            cx.stop_propagation();
            view.update(cx, |view, cx| view.cancel(canceling.clone(), cx))
                .ok();
        },
    )
}

fn stop_button(arm: &SessionArm, view: WeakEntity<SessionView>, cx: &App) -> impl IntoElement {
    let stopping = arm.arm.clone();
    card_button(stop_id(arm), labels::STOP, ButtonKind::Secondary, cx).on_click(move |_, _, cx| {
        cx.stop_propagation();
        view.update(cx, |view, cx| view.stop_arm(stopping.clone(), cx))
            .ok();
    })
}

fn attach_button(
    arm: &SessionArm,
    can_attach: bool,
    view: WeakEntity<SessionView>,
    cx: &App,
) -> AnyElement {
    if !can_attach {
        return card_button(attach_id(arm), labels::ATTACH, ButtonKind::Disabled, cx)
            .tooltip(|window, cx| Tooltip::new(labels::CANT_ATTACH).build(window, cx))
            .on_click(|_, _, cx| cx.stop_propagation())
            .into_any_element();
    }
    let attaching = arm.arm.clone();
    card_button(attach_id(arm), labels::ATTACH, ButtonKind::Secondary, cx)
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            view.update(cx, |view, cx| view.attach(attaching.clone(), window, cx))
                .ok();
        })
        .into_any_element()
}

fn show_the_terminal_button(
    arm: &SessionArm,
    view: WeakEntity<SessionView>,
    cx: &App,
) -> impl IntoElement {
    let shown = arm.arm.clone();
    let id = show_the_terminal_id(arm);
    card_button(id, SHOW_THE_TERMINAL, ButtonKind::Secondary, cx).on_click(move |_, window, cx| {
        cx.stop_propagation();
        view.update(cx, |view, cx| view.show_the_terminal_of(&shown, window, cx))
            .ok();
    })
}

fn card_button(id: String, label: &'static str, kind: ButtonKind, cx: &App) -> Stateful<Div> {
    let selector = id.clone();
    button(SharedString::from(id), label, kind, cx).debug_selector(move || selector)
}
