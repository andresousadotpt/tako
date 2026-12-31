use std::collections::HashSet;

use gpui::{
    Bounds, Context, Entity, EventEmitter, InteractiveElement, IntoElement, ParentElement, Pixels,
    Render, StatefulInteractiveElement, Styled, Task, Window, canvas, div, px,
};
use tako_protocol::learner::DebtReminder as Reminder;
use tako_protocol::task::TaskId;
use tako_protocol::types::SessionId;

use crate::connection::Connection;
use crate::labels::progress as labels;
use crate::link_state::LinkState;
use crate::parts::button::{ButtonKind, button};
use crate::progress_page::{Start, ToClear};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

#[derive(Debug, Clone, PartialEq, Eq)]
struct AskedFor {
    session: SessionId,
    task: TaskId,
    generation: u64,
}

pub struct DebtReminder {
    connection: Entity<Connection>,
    session: Option<SessionId>,
    asked_for: Option<AskedFor>,
    reminder: Option<Reminder>,
    you_saw_it_in: HashSet<SessionId>,
    asking: Task<()>,
}

impl EventEmitter<Start> for DebtReminder {}

impl DebtReminder {
    pub fn new(connection: Entity<Connection>) -> DebtReminder {
        DebtReminder {
            connection,
            session: None,
            asked_for: None,
            reminder: None,
            you_saw_it_in: HashSet::new(),
            asking: Task::ready(()),
        }
    }

    pub fn show(&mut self, session: Option<&SessionId>, cx: &mut Context<DebtReminder>) {
        if self.session.as_ref() == session {
            return;
        }
        self.session = session.cloned();
        self.asked_for = None;
        self.goes_away(cx);
    }

    pub fn goes_away(&mut self, cx: &mut Context<DebtReminder>) {
        self.asking = Task::ready(());
        if self.reminder.take().is_some() {
            cx.notify();
        }
    }

    pub fn is_for(&self, task: &TaskId) -> bool {
        let is_this_one = |asked: &AskedFor| asked.task == *task;
        self.reminder.is_some() && self.asked_for.as_ref().is_some_and(is_this_one)
    }

    pub fn the_task_is_over(&mut self, task: TaskId, cx: &mut Context<DebtReminder>) {
        let Some(session) = self.session.clone() else {
            return;
        };
        let connection = self.connection.read(cx);
        if connection.state() != LinkState::Connected || self.you_saw_it_in.contains(&session) {
            return;
        }
        let asked_for = Some(AskedFor {
            session: session.clone(),
            task,
            generation: connection.generation(),
        });
        if self.asked_for == asked_for {
            return;
        }
        self.asked_for = asked_for;
        self.reminder = None;
        let asking = self.connection.update(cx, |connection, cx| {
            connection.debt_reminder(session.clone(), cx)
        });
        self.asking = cx.spawn(async move |this, cx| {
            let reminder = asking.await.ok().and_then(|reply| reply.reminder);
            this.update(cx, |this, cx| {
                this.reminder = reminder;
                cx.notify();
            })
            .ok();
        });
    }

    fn is_in_front_of_you(&mut self, cx: &mut Context<DebtReminder>) {
        let Some(session) = self.session.clone() else {
            return;
        };
        if self.reminder.is_some() && self.you_saw_it_in.insert(session.clone()) {
            self.connection.update(cx, |connection, cx| {
                connection.you_were_reminded(session, cx)
            });
        }
    }

    fn start(&mut self, cx: &mut Context<DebtReminder>) {
        let oldest = self.reminder.as_ref().map(|reminder| &reminder.oldest);
        if let Some(what) = oldest.and_then(ToClear::of_a_skip) {
            cx.emit(Start(what));
            self.goes_away(cx);
        }
    }

    fn watch_if_you_see_it(cx: &Context<DebtReminder>) -> impl IntoElement + use<> {
        let this = cx.weak_entity();
        canvas(
            move |bounds: Bounds<Pixels>, window, cx| {
                let on_screen = window.content_mask().bounds.contains(&bounds.center());
                if on_screen && window.is_window_active() {
                    cx.defer(move |cx| {
                        this.update(cx, |this, cx| this.is_in_front_of_you(cx)).ok();
                    });
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }
}

impl Render for DebtReminder {
    fn render(&mut self, _: &mut Window, cx: &mut Context<DebtReminder>) -> impl IntoElement {
        let palette = cx.palette();
        let Some(reminder) = &self.reminder else {
            return div();
        };
        let start = button(
            "start-from-the-thread",
            labels::START,
            ButtonKind::Primary,
            cx,
        )
        .debug_selector(|| "start-from-the-thread".to_string())
        .on_click(cx.listener(|this, _, _, cx| this.start(cx)));
        div()
            .debug_selector(|| "debt-reminder".to_string())
            .relative()
            .flex()
            .items_center()
            .gap(px(12.))
            .min_h(px(46.))
            .pl(px(15.))
            .pr(px(13.))
            .rounded(px(12.))
            .border_1()
            .border_color(hsla(palette.ice_strong))
            .bg(hsla(palette.ice))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_role(TextRole::Body, cx)
                    .text_color(hsla(palette.text))
                    .child(labels::you_have_debt(reminder.items)),
            )
            .child(start)
            .child(DebtReminder::watch_if_you_see_it(cx))
    }
}
