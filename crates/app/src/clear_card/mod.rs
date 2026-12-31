pub mod place;
mod view;

use std::time::Instant;

use gpui::{
    App, AppContext, Context, Entity, EventEmitter, KeyBinding, Subscription, Task, Window, actions,
};
use gpui_component::input::{InputEvent, InputState};
use tako_protocol::learner::{LearnerClearParams, LearnerClearResult, WhyNotChecked};
use tako_protocol::types::SessionId;
use tako_protocol::{CallError, code};

use crate::connection::Connection;
use crate::labels::clear_card as labels;
use crate::progress_page::ToClear;
use crate::stopwatch::Stopwatch;

const KEY_CONTEXT: &str = "ClearCard";

actions!(clear_card, [NotNow]);

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("escape", NotNow, Some(KEY_CONTEXT))]);
}

pub struct BackToProgress;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Verdict {
    NoneYet,
    Gap(Option<String>),
    NotChecked(WhyNotChecked),
    NotSent(String),
    Right {
        why: Option<String>,
        left: Option<usize>,
    },
    Stays,
}

struct Asked {
    session: SessionId,
    what: ToClear,
    debt: String,
    field: Entity<InputState>,
    is_second: bool,
    verdict: Verdict,
    checking: Option<Task<()>>,
    counting: Task<()>,
    watch: Stopwatch,
    waits_for_the_editor: bool,
    _events: Subscription,
}

pub struct ClearCard {
    connection: Entity<Connection>,
    asked: Option<Asked>,
}

impl EventEmitter<BackToProgress> for ClearCard {}

impl Verdict {
    fn is_over(&self) -> bool {
        matches!(self, Verdict::Right { .. } | Verdict::Stays)
    }
}

impl ClearCard {
    pub fn new(connection: Entity<Connection>) -> ClearCard {
        ClearCard {
            connection,
            asked: None,
        }
    }

    pub fn ask(
        &mut self,
        session: SessionId,
        what: ToClear,
        window: &mut Window,
        cx: &mut Context<ClearCard>,
    ) {
        let Some(debt) = what.skip.clone() else {
            return;
        };
        let field = cx.new(|cx| InputState::new(window, cx).placeholder(labels::IN_YOUR_WORDS));
        let events = cx.subscribe(&field, |card, _, event, cx| match event {
            InputEvent::PressEnter { .. } => card.check(cx),
            InputEvent::Change | InputEvent::Focus | InputEvent::Blur => cx.notify(),
        });
        field.update(cx, |field, cx| field.focus(window, cx));
        self.asked = Some(Asked {
            session,
            what,
            debt,
            field,
            is_second: false,
            verdict: Verdict::NoneYet,
            checking: None,
            counting: Task::ready(()),
            watch: Stopwatch::default(),
            waits_for_the_editor: false,
            _events: events,
        });
        cx.notify();
    }

    pub fn waits_for_the_editor(&mut self) {
        if let Some(asked) = self.asked.as_mut() {
            asked.waits_for_the_editor = true;
        }
    }

    pub fn takes_the_focus_back(&mut self, window: &mut Window, cx: &mut Context<ClearCard>) {
        let Some(asked) = self.asked.as_mut() else {
            return;
        };
        if std::mem::take(&mut asked.waits_for_the_editor) {
            asked.field.update(cx, |field, cx| field.focus(window, cx));
        }
    }

    pub fn show(&mut self, session: Option<&SessionId>, cx: &mut Context<ClearCard>) {
        let is_here = |asked: &Asked| Some(&asked.session) == session;
        if !self.asked.as_ref().is_some_and(is_here) {
            self.close(cx);
        }
    }

    pub fn asks(&self) -> bool {
        self.asked
            .as_ref()
            .is_some_and(|asked| !asked.verdict.is_over())
    }

    pub fn says_how_it_ended(&self) -> bool {
        self.asked
            .as_ref()
            .is_some_and(|asked| asked.verdict.is_over())
    }

    #[cfg(test)]
    pub fn write_and_check(
        &mut self,
        text: &str,
        window: &mut Window,
        cx: &mut Context<ClearCard>,
    ) {
        if let Some(asked) = self.asked.as_ref() {
            let field = asked.field.clone();
            field.update(cx, |field, cx| {
                field.set_value(text.to_string(), window, cx)
            });
        }
        self.check(cx);
    }

    fn close(&mut self, cx: &mut Context<ClearCard>) {
        if self.asked.take().is_some() {
            cx.notify();
        }
    }

    fn check(&mut self, cx: &mut Context<ClearCard>) {
        let Some(asked) = self.asked.as_mut() else {
            return;
        };
        let text = asked.field.read(cx).value().trim().to_string();
        if text.is_empty() || asked.checking.is_some() || asked.verdict.is_over() {
            return;
        }
        let seconds = asked.watch.shows(Instant::now()).as_secs();
        let params = LearnerClearParams {
            debt: asked.debt.clone(),
            text,
            is_second: asked.is_second,
            seconds: u32::try_from(seconds).unwrap_or(u32::MAX),
        };
        let checking = self
            .connection
            .update(cx, |connection, cx| connection.clear_a_skip(params, cx));
        asked.verdict = Verdict::NoneYet;
        asked.checking = Some(cx.spawn(async move |card, cx| {
            let checked = checking.await;
            card.update(cx, |card, cx| card.checked(checked, cx)).ok();
        }));
        cx.notify();
    }

    fn checked(
        &mut self,
        checked: Result<LearnerClearResult, CallError>,
        cx: &mut Context<ClearCard>,
    ) {
        let Some(asked) = self.asked.as_mut() else {
            return;
        };
        asked.checking = None;
        asked.verdict = match checked {
            Ok(LearnerClearResult::Right { why }) => Verdict::Right { why, left: None },
            Ok(LearnerClearResult::Gap { .. }) if asked.is_second => Verdict::Stays,
            Ok(LearnerClearResult::Gap { gap }) => {
                asked.is_second = true;
                Verdict::Gap(gap)
            }
            Ok(LearnerClearResult::NotChecked { why }) => Verdict::NotChecked(why),
            Err(CallError::Rpc(error)) if error.code != code::INTERNAL_ERROR => {
                Verdict::NotSent(error.message)
            }
            Err(error) => Verdict::NotSent(labels::cant_save(&error.to_string())),
        };
        if matches!(asked.verdict, Verdict::Right { .. }) {
            self.count_what_is_left(cx);
        }
        cx.notify();
    }

    fn count_what_is_left(&mut self, cx: &mut Context<ClearCard>) {
        let listing = self
            .connection
            .update(cx, |connection, cx| connection.learner_debt(cx));
        let counting = cx.spawn(async move |card, cx| {
            let Ok(debt) = listing.await else { return };
            let items = debt.black_boxes.len() + debt.skipped.len();
            card.update(cx, |card, cx| {
                let asked = card.asked.as_mut();
                if let Some(Verdict::Right { left, .. }) = asked.map(|asked| &mut asked.verdict) {
                    *left = Some(items);
                    cx.notify();
                }
            })
            .ok();
        });
        if let Some(asked) = self.asked.as_mut() {
            asked.counting = counting;
        }
    }

    fn is_in_front_of_you(&mut self, is_active: bool) {
        if let Some(asked) = self.asked.as_mut() {
            let now = Instant::now();
            if is_active && asked.checking.is_none() {
                asked.watch.goes_on(now);
            } else {
                asked.watch.stops(now);
            }
        }
    }
}
