use std::collections::BTreeMap;

use gpui::{
    App, AppContext, Bounds, Context, Div, Entity, EventEmitter, IntoElement, ParentElement,
    Pixels, Render, Styled, Subscription, WeakEntity, Window, div, px,
};
use gpui_component::ElementExt;
use gpui_component::input::TextareaState;
use tako_protocol::task::{LoopRun, LoopRunState, Plan, Task};
use tako_protocol::types::SessionId;

use crate::connection::Connection;
use crate::labels;
use crate::learning_session::PickAnother;
use crate::learning_session::clock::Clock;
use crate::learning_session::in_the_run::{strip_of, time_is_up};
use crate::session_view::SessionView;

use self::words::Gate;

pub mod in_view;
mod look;
mod view;
mod words;

pub struct LoopRunCard {
    connection: Entity<Connection>,
    view: WeakEntity<SessionView>,
    session: Option<SessionId>,
    is_going_on: bool,
    room: Option<Pixels>,
    error: Option<String>,
    fields: BTreeMap<Gate, Entity<TextareaState>>,
    clock: Entity<Clock>,
    _clock: Subscription,
}

impl EventEmitter<PickAnother> for LoopRunCard {}

impl LoopRunCard {
    pub fn new(
        connection: Entity<Connection>,
        view: WeakEntity<SessionView>,
        window: &mut Window,
        cx: &mut Context<LoopRunCard>,
    ) -> LoopRunCard {
        let clock = cx.new(|cx| Clock::new(connection.clone(), window, cx));
        LoopRunCard {
            connection,
            view,
            _clock: cx.observe(&clock, |_, _, cx| cx.notify()),
            clock,
            session: None,
            is_going_on: false,
            room: None,
            error: None,
            fields: BTreeMap::new(),
        }
    }

    #[cfg(test)]
    pub fn looks_away(&self, cx: &mut Context<LoopRunCard>) {
        self.clock.update(cx, |clock, cx| clock.stands_still(cx));
    }

    pub fn show(&mut self, session: Option<SessionId>, cx: &mut Context<LoopRunCard>) {
        if self.session == session {
            return;
        }
        self.clock
            .update(cx, |clock, cx| clock.show(session.clone(), cx));
        self.session = session;
        self.is_going_on = false;
        self.error = None;
        cx.notify();
    }

    pub fn waits_at_a_gate(&self, cx: &App) -> bool {
        let run = self.task(cx).and_then(|task| task.run.as_ref());
        run.is_some_and(|run| matches!(run.state, LoopRunState::WaitsForYou { .. }))
    }

    pub fn go_on(&mut self, cx: &mut Context<LoopRunCard>) {
        if self.is_going_on {
            return;
        }
        let Some(task) = self.task(cx) else {
            return;
        };
        let (session, id) = (task.session.clone(), task.task.clone());
        let words = self.your_words(cx);
        self.is_going_on = true;
        self.error = None;
        let going_on = self.connection.update(cx, |connection, cx| {
            connection.go_on(session.clone(), id.clone(), words, cx)
        });
        cx.notify();
        cx.spawn(async move |card, cx| {
            let went_on = going_on.await;
            card.update(cx, |card, cx| {
                if went_on.is_ok() {
                    card.fields.remove(&(session.clone(), id));
                }
                if card.session.as_ref() != Some(&session) {
                    return;
                }
                card.is_going_on = false;
                card.error = went_on
                    .err()
                    .map(|error| labels::loop_run::couldnt_go_on(&error.to_string()));
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn stages(&self, run: &LoopRun, plan: Option<&Plan>, window: &Window, cx: &App) -> Div {
        let whole = look::strip(run, plan);
        let strip = match self.room {
            Some(room) => look::that_fits(whole, f32::from(room), |strip| strip.width(window, cx)),
            None => whole,
        };
        strip.render(window, cx)
    }

    fn teaches_you(&self, cx: &App) -> bool {
        self.task(cx).is_some_and(|task| task.learning.is_some())
    }

    fn task<'a>(&self, cx: &'a App) -> Option<&'a Task> {
        let session = self.session.as_ref()?;
        let live = self.connection.read(cx).live_sessions().session(session)?;
        live.info().task.as_ref()
    }
}

impl Render for LoopRunCard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<LoopRunCard>) -> impl IntoElement {
        self.make_the_field(window, cx);
        let Some(task) = self.task(cx).cloned() else {
            return div();
        };
        let (Some(run), plan) = (&task.run, task.plan.as_ref()) else {
            return div();
        };
        let strip = match strip_of(&task, &self.clock, cx) {
            Some(strip) => strip.render(self.room.map(f32::from), window, cx),
            None => self.stages(run, plan, window, cx),
        };
        let room = self.room;
        let card = cx.weak_entity();
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(strip)
            .children(time_is_up(&task, &self.clock, cx))
            .children(self.below_the_strip(run, plan, window, cx))
            .on_prepaint(move |bounds: Bounds<Pixels>, window, cx| {
                let width = bounds.size.width;
                if room != Some(width) {
                    window.defer(cx, move |_, cx| {
                        card.update(cx, |card, cx| {
                            card.room = Some(width);
                            cx.notify();
                        })
                        .ok();
                    });
                }
            })
    }
}
