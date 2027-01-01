mod view;

use std::time::Duration;

use gpui::{App, Context, Entity, FocusHandle, KeyBinding, Pixels, Task, Window, actions};
use tako_protocol::task::{LoopRunState, Task as TakoTask, TaskId};
use tako_protocol::trace::{TaskTraceParams, TraceNow, TraceReply};
use tako_protocol::types::SessionId;

use super::cards::FocusOn;
use crate::connection::Connection;
use crate::labels;

const KEY_CONTEXT: &str = "TraceCard";
const TICK: Duration = Duration::from_secs(1);

actions!(trace, [SkipTheRest]);

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("escape", SkipTheRest, Some(KEY_CONTEXT))]);
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Place {
    task: TaskId,
    is_a_question: bool,
    hop: usize,
}

struct Asked {
    place: Place,
    seconds_open: u32,
    is_sending: bool,
    trouble: Option<String>,
}

pub struct TraceCard {
    connection: Entity<Connection>,
    session: Option<SessionId>,
    asked: Option<Asked>,
    clock: Option<Task<()>>,
    is_seen: bool,
    room: Option<Pixels>,
    go_on: FocusHandle,
}

pub fn asks(task: &TakoTask) -> bool {
    let run = task.run.as_ref();
    let waits = run.is_some_and(|run| run.state == LoopRunState::WaitsForYourPart);
    waits && task.trace().is_some_and(|own| own.asks())
}

fn place_of(task: &TakoTask) -> Option<Place> {
    let learning = task.learning.as_ref()?;
    let (is_a_question, hop) = match &learning.trace {
        Some(own) if own.now == TraceNow::Over => return None,
        Some(own) => (own.asks(), own.hops.len()),
        None if learning.has_no_path => (false, 0),
        None => return None,
    };
    Some(Place {
        task: task.task.clone(),
        is_a_question,
        hop,
    })
}

impl TraceCard {
    pub fn new(connection: Entity<Connection>, cx: &mut Context<TraceCard>) -> TraceCard {
        TraceCard {
            connection,
            session: None,
            asked: None,
            clock: None,
            is_seen: false,
            room: None,
            go_on: cx.focus_handle().tab_index(0).tab_stop(true),
        }
    }

    pub fn show(&mut self, session: Option<SessionId>, cx: &mut Context<TraceCard>) {
        if self.session != session {
            self.session = session;
            self.asked = None;
            self.clock = None;
            cx.notify();
        }
    }

    pub fn follow(&mut self, window: &Window, cx: &mut Context<TraceCard>) -> Option<FocusOn> {
        self.is_seen = window.is_window_active();
        let Some(place) = self.task(cx).and_then(place_of) else {
            self.asked = None;
            self.clock = None;
            return None;
        };
        let before = self.asked.as_ref().map(|own| &own.place);
        if before == Some(&place) {
            return None;
        }
        let goes_on_asking = before.is_some_and(|before| {
            before.task == place.task && before.is_a_question && place.is_a_question
        });
        let focus = match place.is_a_question {
            true if goes_on_asking => None,
            true => Some(FocusOn::TheComposer),
            false => Some(FocusOn::This(self.go_on.clone())),
        };
        self.asked = Some(Asked {
            place,
            seconds_open: 0,
            is_sending: false,
            trouble: None,
        });
        if self.clock.is_none() {
            self.clock = Some(cx.spawn(async move |card, cx| {
                loop {
                    cx.background_executor().timer(TICK).await;
                    if card.update(cx, TraceCard::tick).is_err() {
                        return;
                    }
                }
            }));
        }
        focus
    }

    fn tick(&mut self, cx: &mut Context<TraceCard>) {
        let is_seen = std::mem::take(&mut self.is_seen);
        if let Some(asked) = self.asked.as_mut().filter(|own| is_seen && !own.is_sending) {
            asked.seconds_open += 1;
        }
        cx.notify();
    }

    fn task<'a>(&self, cx: &'a App) -> Option<&'a TakoTask> {
        let sessions = self.connection.read(cx).live_sessions();
        let live = sessions.session(self.session.as_ref()?)?;
        live.info().task.as_ref()
    }

    pub fn params_of(&self, reply: TraceReply, cx: &App) -> Option<TaskTraceParams> {
        let task = self.task(cx)?;
        let place = place_of(task)?;
        let asked = self.asked.as_ref().filter(|own| own.place == place);
        Some(TaskTraceParams {
            session: self.session.clone()?,
            task: place.task,
            hop: place.hop,
            reply,
            seconds: asked.map_or(0, |own| own.seconds_open),
        })
    }

    pub fn answers(&mut self, reply: TraceReply, cx: &mut Context<TraceCard>) {
        let Some(params) = self.params_of(reply, cx) else {
            return;
        };
        let Some(asked) = self.asked.as_mut().filter(|own| !own.is_sending) else {
            return;
        };
        asked.is_sending = true;
        asked.trouble = None;
        let place = asked.place.clone();
        let sending = self
            .connection
            .update(cx, |connection, cx| connection.answer_trace(params, cx));
        cx.notify();
        cx.spawn(async move |card, cx| {
            let sent = sending.await;
            card.update(cx, |card, cx| {
                if let Some(asked) = card.asked.as_mut().filter(|own| own.place == place) {
                    asked.is_sending = false;
                    asked.trouble = sent.err().map(|error| {
                        let what = labels::explain::SEND_YOUR_ANSWER;
                        labels::task::tako_couldnt(what, &error.to_string())
                    });
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn skips_the_rest(&mut self, cx: &mut Context<TraceCard>) {
        if self.task(cx).is_some_and(asks) {
            self.answers(TraceReply::Skip, cx);
        }
    }
}
