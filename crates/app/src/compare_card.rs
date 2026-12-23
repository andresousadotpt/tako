use std::collections::{BTreeMap, BTreeSet};

use gpui::{
    App, Context, Entity, EventEmitter, FocusHandle, IntoElement, KeyBinding, ParentElement,
    Render, Styled, Window, actions, div,
};
use tako_app::live_sessions::LiveSession;
use tako_protocol::CallError;
use tako_protocol::arm::ArmId;
use tako_protocol::task::{Compare, CompareId, CompareOutcome, Pin, PinKind, Task};
use tako_protocol::types::{Empty, SessionId};

use crate::connection::Connection;
use crate::labels::{self, Composer};
use crate::plan_card::{FocusNext, FocusPrevious};
use crate::side_pane::SidePane;
use crate::transcript_view::ROW_GAP;

mod columns;
mod draw;

const KEY_CONTEXT: &str = "CompareCard";

actions!(compare, [FoldOrOpen]);

pub fn bind_keys(cx: &mut App) {
    let context = Some(KEY_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("space", FoldOrOpen, context),
        KeyBinding::new("tab", FocusNext, context),
        KeyBinding::new("shift-tab", FocusPrevious, context),
    ]);
}

pub struct AskedTheArm(pub ArmId);

impl EventEmitter<AskedTheArm> for CompareCards {}

pub struct CompareCards {
    connection: Entity<Connection>,
    side_pane: Entity<SidePane>,
    session: Option<SessionId>,
    you_opened: BTreeMap<CompareId, bool>,
    shows_every_file: BTreeSet<CompareId>,
    closing: BTreeSet<CompareId>,
    trouble: Option<(CompareId, String)>,
    focus: BTreeMap<CompareId, FocusHandle>,
    seen: BTreeSet<CompareId>,
}

impl CompareCards {
    pub fn new(connection: Entity<Connection>, side_pane: Entity<SidePane>) -> CompareCards {
        CompareCards {
            connection,
            side_pane,
            session: None,
            you_opened: BTreeMap::new(),
            shows_every_file: BTreeSet::new(),
            closing: BTreeSet::new(),
            trouble: None,
            focus: BTreeMap::new(),
            seen: BTreeSet::new(),
        }
    }

    pub fn show(&mut self, session: Option<SessionId>, cx: &mut Context<CompareCards>) {
        if self.session == session {
            return;
        }
        *self = CompareCards {
            session,
            ..CompareCards::new(self.connection.clone(), self.side_pane.clone())
        };
        cx.notify();
    }

    pub fn focus_of_a_new_one(&mut self, cx: &mut Context<CompareCards>) -> Option<FocusHandle> {
        let compares = self.compares(cx).to_vec();
        self.sync_focus(&compares, cx);
        let new = compares
            .iter()
            .rfind(|compare| self.is_unfolded(compare) && !self.seen.contains(&compare.compare));
        let focus = new.and_then(|compare| self.focus.get(&compare.compare).cloned());
        self.seen
            .extend(compares.iter().map(|compare| compare.compare.clone()));
        focus
    }

    fn live<'a>(&self, cx: &'a App) -> Option<&'a LiveSession> {
        let session = self.session.as_ref()?;
        self.connection.read(cx).live_sessions().session(session)
    }

    fn task<'a>(&self, cx: &'a App) -> Option<&'a Task> {
        self.live(cx)?.info().task.as_ref()
    }

    fn compares<'a>(&self, cx: &'a App) -> &'a [Compare] {
        self.task(cx).map_or(&[], |task| &task.compares)
    }

    fn is_unfolded(&self, compare: &Compare) -> bool {
        let needs_reading = compare.is_open() && compare.outcome() != CompareOutcome::Right;
        self.you_opened
            .get(&compare.compare)
            .copied()
            .unwrap_or(needs_reading)
    }

    fn fold_or_open(&mut self, compare: &Compare, cx: &mut Context<CompareCards>) {
        let is_unfolded = self.is_unfolded(compare);
        self.you_opened
            .insert(compare.compare.clone(), !is_unfolded);
        cx.notify();
    }

    fn show_every_file(&mut self, compare: CompareId, cx: &mut Context<CompareCards>) {
        self.shows_every_file.insert(compare);
        cx.notify();
    }

    fn got_it(&mut self, compare: &CompareId, cx: &mut Context<CompareCards>) {
        let Some(task) = self.task(cx) else {
            return;
        };
        let (session, task) = (task.session.clone(), task.task.clone());
        let compare = compare.clone();
        self.trouble = None;
        self.closing.insert(compare.clone());
        let closing = self.connection.update(cx, |connection, cx| {
            connection.close_compare(session, task, compare.clone(), cx)
        });
        cx.notify();
        cx.spawn(async move |cards, cx| {
            let closed = closing.await;
            cards
                .update(cx, |cards, cx| {
                    cards.closing.remove(&compare);
                    if closed.is_ok() {
                        cards.you_opened.remove(&compare);
                    }
                    cards.show_trouble(compare, labels::compare::CLOSE_THE_COMPARE, closed);
                    cx.notify();
                })
                .ok();
        })
        .detach();
    }

    fn can_ask(&self, arm: &ArmId, cx: &App) -> bool {
        self.live(cx)
            .and_then(|live| live.arm_info(arm))
            .is_some_and(|info| Composer::of(info).can_send())
    }

    fn ask_the_arm(&mut self, compare: &Compare, cx: &mut Context<CompareCards>) {
        let Some(question) = compare.follow_up.clone() else {
            return;
        };
        let by = compare.by.clone();
        if !self.can_ask(&by.arm, cx) {
            return;
        }
        self.trouble = None;
        let asking = self.connection.update(cx, |connection, cx| {
            connection.prompt_arm(by.arm.clone(), question, cx)
        });
        cx.emit(AskedTheArm(by.arm));
        cx.notify();
        let compare = compare.compare.clone();
        cx.spawn(async move |cards, cx| {
            let asked = asking.await;
            cards
                .update(cx, |cards, cx| {
                    let what = labels::compare::ask_the_arm(&by.name);
                    cards.show_trouble(compare, &what, asked);
                    cx.notify();
                })
                .ok();
        })
        .detach();
    }

    fn show_trouble(&mut self, compare: CompareId, what: &str, result: Result<Empty, CallError>) {
        if let Err(error) = result {
            let text = labels::task::tako_couldnt(what, &error.to_string());
            self.trouble = Some((compare, text));
        }
    }

    fn pin_to_show<'a>(&self, compare: &'a Compare, kind: PinKind, cx: &App) -> Option<&'a Pin> {
        let pin = compare.pins.iter().find(|pin| pin.kind == kind)?;
        let is_there = self.side_pane.read(cx).can_show(pin, &compare.by.arm, cx);
        is_there.then_some(pin)
    }

    fn show_pin(&mut self, pin: &Pin, arm: &ArmId, cx: &mut Context<CompareCards>) {
        self.side_pane
            .update(cx, |pane, cx| pane.show_pin(pin, arm, cx));
    }

    fn sync_focus(&mut self, compares: &[Compare], cx: &mut Context<CompareCards>) {
        for compare in compares {
            self.focus
                .entry(compare.compare.clone())
                .or_insert_with(|| cx.focus_handle().tab_index(0).tab_stop(true));
        }
    }
}

impl Render for CompareCards {
    fn render(&mut self, _: &mut Window, cx: &mut Context<CompareCards>) -> impl IntoElement {
        let compares = self.compares(cx).to_vec();
        self.sync_focus(&compares, cx);
        div()
            .flex()
            .flex_col()
            .gap(ROW_GAP)
            .children(compares.iter().map(|compare| self.card(compare, cx)))
    }
}
