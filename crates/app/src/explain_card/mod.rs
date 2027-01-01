mod view;

pub use view::how_it_ended;

use std::collections::HashMap;
use std::time::Duration;

use gpui::{
    App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, KeyBinding,
    Subscription, Task, Window, actions,
};
use gpui_component::input::{InputEvent, InputState};
use tako_protocol::explain::{ExplainBack, ExplainReply, ExplainState, TaskExplainParams};
use tako_protocol::task::{Task as TakoTask, TaskId};
use tako_protocol::types::SessionId;

use crate::connection::Connection;
use crate::editor::view::OpenInEditor;
use crate::labels;
use crate::labels::explain as texts;
use crate::pull_requests::Offer;

const TICK: Duration = Duration::from_secs(1);
const KEY_CONTEXT: &str = "ExplainCard";

actions!(explain, [PickFirst, PickSecond, PickThird]);

pub fn bind_keys(cx: &mut App) {
    let on_the_card = Some(KEY_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("1", PickFirst, on_the_card),
        KeyBinding::new("2", PickSecond, on_the_card),
        KeyBinding::new("3", PickThird, on_the_card),
    ]);
}

pub struct GoesOn(pub Offer);

struct Asked {
    task: TaskId,
    seconds_open: u32,
    field: Entity<InputState>,
    tries_again: bool,
    is_sending: bool,
    trouble: Option<String>,
    _events: Subscription,
}

pub struct ExplainCard {
    connection: Entity<Connection>,
    session: Option<SessionId>,
    asked: HashMap<SessionId, Asked>,
    waiting: HashMap<SessionId, Offer>,
    was_drawn: bool,
    clock: Option<Task<()>>,
    focus: FocusHandle,
}

impl EventEmitter<GoesOn> for ExplainCard {}
impl EventEmitter<OpenInEditor> for ExplainCard {}

impl ExplainCard {
    pub fn new(connection: Entity<Connection>, cx: &mut Context<ExplainCard>) -> ExplainCard {
        ExplainCard {
            connection,
            session: None,
            asked: HashMap::new(),
            waiting: HashMap::new(),
            was_drawn: false,
            clock: None,
            focus: cx.focus_handle().tab_index(0).tab_stop(true),
        }
    }

    fn start_the_clock(&mut self, window: &mut Window, cx: &mut Context<ExplainCard>) {
        self.clock = Some(cx.spawn_in(window, async move |card, cx| {
            loop {
                cx.background_executor().timer(TICK).await;
                let ticked = card.update_in(cx, |card, window, _| card.tick(window));
                if ticked.is_err() {
                    return;
                }
            }
        }));
    }

    fn tick(&mut self, window: &Window) {
        let is_seen = std::mem::take(&mut self.was_drawn) && window.is_window_active();
        let asked = self
            .session
            .as_ref()
            .and_then(|own| self.asked.get_mut(own));
        if let Some(asked) = asked.filter(|asked| is_seen && !asked.is_sending) {
            asked.seconds_open += 1;
        }
    }

    pub fn follow(
        &mut self,
        session: &SessionId,
        window: &mut Window,
        cx: &mut Context<ExplainCard>,
    ) -> bool {
        self.session = Some(session.clone());
        let is_new = self.asks_now(session, window, cx);
        if !self.is_shown(cx) {
            self.clock = None;
        } else if self.clock.is_none() {
            self.start_the_clock(window, cx);
        }
        is_new
    }

    fn asks_now(
        &mut self,
        session: &SessionId,
        window: &mut Window,
        cx: &mut Context<ExplainCard>,
    ) -> bool {
        let Some(task) = self.task(cx).map(|task| task.task.clone()) else {
            return false;
        };
        let Some(explain) = self.explain(cx).cloned() else {
            self.asked.remove(session);
            return false;
        };
        if explain.is_over() {
            self.asked.remove(session);
            if let Some(offer) = self.waiting.remove(session) {
                cx.emit(GoesOn(offer));
            }
            return false;
        }
        let is_known = |asked: &Asked| asked.task == task;
        if self.asked.get(session).is_some_and(is_known) {
            return false;
        }
        let text = match &explain.state {
            ExplainState::Checking { text, .. } | ExplainState::OneGap { text, .. } => text.clone(),
            _ => String::new(),
        };
        self.asked
            .insert(session.clone(), Asked::new(task, text, window, cx));
        true
    }

    pub fn where_you_answer(&self, cx: &App) -> Option<FocusHandle> {
        let asked = self.asked()?;
        if self.explain(cx).is_some_and(has_reasons) {
            return Some(self.focus.clone());
        }
        Some(asked.field.focus_handle(cx))
    }

    #[cfg(test)]
    pub fn write(&self, words: &str, window: &mut Window, cx: &mut Context<ExplainCard>) {
        if let Some(asked) = self.asked() {
            asked.field.update(cx, |field, cx| {
                field.set_value(words.to_string(), window, cx);
                field.focus(window, cx);
            });
        }
    }

    fn asked(&self) -> Option<&Asked> {
        self.asked.get(self.session.as_ref()?)
    }

    fn asked_mut(&mut self) -> Option<&mut Asked> {
        self.asked.get_mut(self.session.as_ref()?)
    }

    fn task<'a>(&self, cx: &'a App) -> Option<&'a TakoTask> {
        let sessions = self.connection.read(cx).live_sessions();
        let live = sessions.session(self.session.as_ref()?)?;
        live.info().task.as_ref()
    }

    fn explain<'a>(&self, cx: &'a App) -> Option<&'a ExplainBack> {
        let explain = self.task(cx)?.explain.as_ref()?;
        explain.is_shown().then_some(explain)
    }

    pub fn is_shown(&self, cx: &App) -> bool {
        self.asked().is_some() && self.explain(cx).is_some_and(|explain| !explain.is_over())
    }

    pub fn comes_before(&mut self, offer: Offer, cx: &mut Context<ExplainCard>) -> bool {
        let waits = self.task(cx).and_then(TakoTask::explain_to_wait_for);
        let Some(state) = waits.map(|explain| explain.state.clone()) else {
            return false;
        };
        let Some(session) = self.session.clone() else {
            return false;
        };
        self.waiting.insert(session, offer);
        if state == ExplainState::Ready {
            self.send(ExplainReply::Ask, cx);
        }
        true
    }

    fn check(&mut self, cx: &mut Context<ExplainCard>) {
        let text = self.asked().map(|asked| asked.field.read(cx).value());
        let text = text.unwrap_or_default().trim().to_string();
        if !text.is_empty() {
            self.send(ExplainReply::Check { text }, cx);
        }
    }

    fn check_again(&mut self, cx: &mut Context<ExplainCard>) {
        let text = match self.explain(cx).map(|explain| &explain.state) {
            Some(ExplainState::NotChecked { text, .. }) => text.clone(),
            _ => return,
        };
        self.send(ExplainReply::Check { text }, cx);
    }

    fn teaches_you(&self, cx: &App) -> bool {
        self.task(cx).is_some_and(|task| task.learning.is_some())
    }

    fn try_again(&mut self, window: &mut Window, cx: &mut Context<ExplainCard>) {
        if let Some(asked) = self.asked_mut() {
            asked.tries_again = true;
            let field = asked.field.clone();
            field.update(cx, |field, cx| {
                let end = field.value().len();
                field.set_selected_range(end..end, cx);
                field.focus(window, cx);
            });
        }
        cx.notify();
    }

    fn pick(&mut self, choice: usize, cx: &mut Context<ExplainCard>) {
        let is_there = self.explain(cx).is_some_and(|explain| {
            explain.state == ExplainState::Open && choice < explain.reasons.len()
        });
        if is_there {
            self.send(ExplainReply::Pick { choice }, cx);
        }
    }

    fn skip(&mut self, cx: &mut Context<ExplainCard>) {
        self.send(ExplainReply::Skip, cx);
    }

    fn send(&mut self, reply: ExplainReply, cx: &mut Context<ExplainCard>) {
        let (Some(session), Some(task)) = (self.session.clone(), self.task(cx)) else {
            return;
        };
        let task = task.task.clone();
        if self.asked().is_some_and(|asked| asked.is_sending) {
            return;
        }
        let seconds = self.asked().map_or(0, |asked| asked.seconds_open);
        if let Some(asked) = self.asked_mut() {
            asked.is_sending = true;
            asked.trouble = None;
            asked.tries_again = false;
        }
        let only_asks = reply == ExplainReply::Ask;
        let what = if self.explain(cx).is_some_and(has_reasons) {
            texts::SEND_YOUR_ANSWER
        } else {
            texts::SEND_YOUR_SENTENCE
        };
        let params = TaskExplainParams {
            session: session.clone(),
            task,
            reply,
            seconds,
        };
        let sending = self
            .connection
            .update(cx, |connection, cx| connection.explain_back(params, cx));
        cx.notify();
        cx.spawn(async move |card, cx| {
            let sent = sending.await;
            card.update(cx, |card, cx| {
                if let Some(asked) = card.asked.get_mut(&session) {
                    asked.is_sending = false;
                }
                if let Err(error) = sent {
                    let trouble = labels::task::tako_couldnt(what, &error.to_string());
                    card.not_sent(&session, only_asks, trouble, cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn not_sent(
        &mut self,
        session: &SessionId,
        only_asks: bool,
        trouble: String,
        cx: &mut Context<ExplainCard>,
    ) {
        if only_asks {
            let is_here = self.session.as_ref() == Some(session);
            if let Some(offer) = self.waiting.remove(session).filter(|_| is_here) {
                cx.emit(GoesOn(offer));
            }
        } else if let Some(asked) = self.asked.get_mut(session) {
            asked.tries_again = true;
            asked.trouble = Some(trouble);
        }
    }
}

fn has_reasons(explain: &ExplainBack) -> bool {
    !explain.reasons.is_empty()
}

impl Asked {
    fn new(
        task: TaskId,
        text: String,
        window: &mut Window,
        cx: &mut Context<ExplainCard>,
    ) -> Asked {
        let field = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(texts::IN_ONE_SENTENCE)
                .default_value(text)
        });
        let events = cx.subscribe(&field, |card, _, event, cx| match event {
            InputEvent::PressEnter { .. } => card.check(cx),
            InputEvent::Change | InputEvent::Focus | InputEvent::Blur => cx.notify(),
        });
        Asked {
            task,
            seconds_open: 0,
            field,
            tries_again: false,
            is_sending: false,
            trouble: None,
            _events: events,
        }
    }
}
