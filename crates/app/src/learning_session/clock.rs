use std::time::Duration;

use gpui::{App, Context, Entity, Subscription, Task, Window};
use tako_protocol::learning_session::LearningSession;
use tako_protocol::task::Task as TakoTask;
use tako_protocol::types::SessionId;

use super::steps::{Step, step_of};
use crate::connection::Connection;
use crate::labels::learning_session as texts;

const TICK: Duration = Duration::from_secs(1);
const MINUTE: u32 = 60;
const SHORT_TIME: u32 = 5 * MINUTE;

pub struct Clock {
    connection: Entity<Connection>,
    session: Option<SessionId>,
    is_in_front: bool,
    ticking: Option<Task<()>>,
    is_sending: bool,
    trouble: Option<String>,
    _subscriptions: [Subscription; 2],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimeShown {
    pub text: String,
    pub is_short: bool,
}

pub fn left(learning: &LearningSession, used: u32) -> Option<u32> {
    let limit = learning.minutes * MINUTE;
    (!learning.time.has_no_limit).then(|| limit.saturating_sub(used))
}

pub fn shown(left: Option<u32>, is_in_front: bool) -> TimeShown {
    let text = match left {
        None => texts::NO_TIME_LIMIT.to_string(),
        Some(0) => texts::TIMES_UP.to_string(),
        Some(left) if is_in_front => texts::min_left(left),
        Some(left) => texts::paused(left),
    };
    TimeShown {
        text,
        is_short: left.is_some_and(|left| left <= SHORT_TIME),
    }
}

impl Clock {
    pub fn new(
        connection: Entity<Connection>,
        window: &mut Window,
        cx: &mut Context<Clock>,
    ) -> Clock {
        let subscriptions = [
            cx.observe(&connection, |clock, _, cx| clock.goes_on_or_stops(cx)),
            cx.observe_window_activation(window, |clock, window, cx| {
                clock.is_in_front = window.is_window_active();
                clock.goes_on_or_stops(cx);
                cx.notify();
            }),
        ];
        Clock {
            connection,
            session: None,
            is_in_front: window.is_window_active(),
            ticking: None,
            is_sending: false,
            trouble: None,
            _subscriptions: subscriptions,
        }
    }

    pub fn show(&mut self, session: Option<SessionId>, cx: &mut Context<Clock>) {
        if self.session == session {
            return;
        }
        self.send_what_was_used(cx);
        self.session = session;
        self.trouble = None;
        self.goes_on_or_stops(cx);
        cx.notify();
    }

    #[cfg(test)]
    pub fn stands_still(&mut self, cx: &mut Context<Clock>) {
        self.is_in_front = false;
        cx.notify();
    }

    pub fn trouble(&self) -> Option<&String> {
        self.trouble.as_ref()
    }

    pub fn time(&self, task: &TakoTask, cx: &App) -> Option<TimeShown> {
        let is_the_last = step_of(task)? == Step::Close;
        let time = shown(self.left(task, cx), self.is_in_front);
        Some(TimeShown {
            is_short: time.is_short && !is_the_last,
            ..time
        })
    }

    pub fn is_up(&self, task: &TakoTask, cx: &App) -> bool {
        let still_works = step_of(task).is_some_and(|step| step < Step::Close);
        still_works && self.left(task, cx) == Some(0)
    }

    fn left(&self, task: &TakoTask, cx: &App) -> Option<u32> {
        let used = self.connection.read(cx).learning_time(task);
        left(task.learning.as_ref()?, used)
    }

    fn task<'a>(&self, cx: &'a App) -> Option<&'a TakoTask> {
        let sessions = self.connection.read(cx).live_sessions();
        let live = sessions.session(self.session.as_ref()?)?;
        live.info().task.as_ref()
    }

    fn counts(&self, cx: &App) -> bool {
        let step = self.task(cx).and_then(step_of);
        self.is_in_front && step.is_some_and(|step| step > Step::Pick)
    }

    fn goes_on_or_stops(&mut self, cx: &mut Context<Clock>) {
        if !self.counts(cx) {
            if self.ticking.take().is_some() {
                self.send_what_was_used(cx);
            }
            return;
        }
        if self.ticking.is_none() {
            self.ticking = Some(cx.spawn(async move |clock, cx| {
                loop {
                    cx.background_executor().timer(TICK).await;
                    if clock.update(cx, Clock::tick).is_err() {
                        return;
                    }
                }
            }));
        }
    }

    fn tick(&mut self, cx: &mut Context<Clock>) {
        let before = self.task(cx).map(|task| self.time(task, cx));
        let Some(task) = self.task(cx) else {
            return;
        };
        let (session, task) = (task.session.clone(), task.task.clone());
        self.connection.update(cx, |connection, cx| {
            connection.a_second_of_learning(&session, &task, cx)
        });
        if before != self.task(cx).map(|task| self.time(task, cx)) {
            cx.notify();
        }
    }

    fn send_what_was_used(&self, cx: &mut Context<Clock>) {
        if let Some(task) = self.task(cx) {
            let of = (task.session.clone(), task.task.clone());
            self.connection.update(cx, |connection, cx| {
                connection.send_the_learning_time(of, cx)
            });
        }
    }

    pub fn keeps_going(&mut self, cx: &mut Context<Clock>) {
        let Some(task) = self.task(cx).filter(|_| !self.is_sending) else {
            return;
        };
        let (session, task) = (task.session.clone(), task.task.clone());
        self.is_sending = true;
        self.trouble = None;
        let sending = self.connection.update(cx, |connection, cx| {
            connection.turn_the_limit_off(session, task, cx)
        });
        cx.notify();
        cx.spawn(async move |clock, cx| {
            let sent = sending.await;
            clock
                .update(cx, |clock, cx| {
                    clock.is_sending = false;
                    clock.trouble = sent
                        .err()
                        .map(|error| texts::couldnt_go_on(&error.to_string()));
                    cx.notify();
                })
                .ok();
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_time_says_what_is_left_and_when_it_stands_still() {
        let says = |left: Option<u32>, is_in_front: bool| {
            let shown = shown(left, is_in_front);
            (shown.text, shown.is_short)
        };
        let plain = |text: &str| (text.to_string(), false);
        assert_eq!(says(Some(18 * 60), true), plain("18 min left"));
        assert_eq!(says(Some(18 * 60), false), plain("Paused · 18 min left"));
        assert_eq!(says(None, false), plain("No time limit"));
        assert_eq!(says(Some(300), true), ("5 min left".to_string(), true));
        assert_eq!(says(Some(0), true), ("Time's up".to_string(), true));
    }
}
