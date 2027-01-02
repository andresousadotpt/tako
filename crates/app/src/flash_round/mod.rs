pub mod at_work;
mod offer;
#[cfg(test)]
mod preview_steps;
mod quiet;
mod view;

use std::collections::BTreeSet;
use std::time::Duration;

use gpui::{
    App, AppContext, Context, Entity, EventEmitter, FocusHandle, KeyBinding, Subscription, Task,
    Window, actions,
};
use jiff::ZonedDateTime;
use jiff::civil::Date;
use tako_app::live_sessions::LiveSession;
use tako_protocol::practice::{
    Asks, ItemRef, ItemSource, PracticeAnswerParams, PracticeAnswerResult, PracticeItem,
    PracticeQuickItemParams, PracticeQuickItemResult, PracticeReply, PracticeSetAsideParams,
    PracticeSkipParams, PracticeSourceParams, Recall, SetAside, Verdict,
};
use tako_protocol::types::SessionId;
use tako_protocol::{CallError, code};

use self::at_work::{AtWork, who_works};
use self::offer::Offer;
use self::quiet::Quiet;
pub use self::quiet::QuietMoment;
use crate::connection::Connection;
use crate::labels::flash_round as labels;
use crate::link_state::LinkState;
use crate::stopwatch::Stopwatch;

pub const SETTING: &str = "flash_rounds";
const KEY_CONTEXT: &str = "FlashRound";
const NEXT_AFTER: Duration = Duration::from_secs(1);

actions!(
    flash_round,
    [
        PickFirst, PickSecond, PickThird, PickFourth, FlipOrGoOn, Stop
    ]
);

pub fn bind_keys(cx: &mut App) {
    let on_the_card = Some(KEY_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("1", PickFirst, on_the_card),
        KeyBinding::new("2", PickSecond, on_the_card),
        KeyBinding::new("3", PickThird, on_the_card),
        KeyBinding::new("4", PickFourth, on_the_card),
        KeyBinding::new("space", FlipOrGoOn, on_the_card),
        KeyBinding::new("escape", Stop, on_the_card),
    ]);
}

pub struct BackToTheComposer;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Popover {
    ReadThis,
    Source,
}

#[derive(Default)]
struct Open {
    is_flipped: bool,
    is_sending: bool,
    trouble: Option<String>,
}

struct Answered {
    choice: Option<usize>,
    result: PracticeAnswerResult,
    waits_for_you: bool,
}

enum Step {
    Open(Open),
    Answered(Box<Answered>),
    Aside(SetAside),
}

struct Round {
    session: SessionId,
    total: usize,
    place: usize,
    seen: Vec<ItemRef>,
    arms_are_done: bool,
    item: PracticeItem,
    step: Step,
    popover: Option<Popover>,
    source: Option<Option<String>>,
    watch: Stopwatch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    Next,
    Same,
}

pub struct FlashRound {
    connection: Entity<Connection>,
    session: Option<SessionId>,
    is_hidden: bool,
    asked_for: BTreeSet<SessionId>,
    offer: Option<Offer>,
    round: Option<Round>,
    skipped: (Date, Vec<ItemRef>),
    quiet: Quiet,
    asking: Option<Task<()>>,
    getting: Option<Task<()>>,
    going_on: Option<Task<()>>,
    focus: FocusHandle,
    start: FocusHandle,
    next: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<QuietMoment> for FlashRound {}
impl EventEmitter<BackToTheComposer> for FlashRound {}

impl Round {
    fn new(session: SessionId, total: usize, item: PracticeItem) -> Round {
        Round {
            session,
            total,
            place: 1,
            seen: vec![item.item.clone()],
            arms_are_done: false,
            item,
            step: Step::Open(Open::default()),
            popover: None,
            source: None,
            watch: Stopwatch::default(),
        }
    }

    fn is_for(&self, item: &ItemRef) -> bool {
        self.item.item == *item
    }

    fn open(&mut self) -> Option<&mut Open> {
        match &mut self.step {
            Step::Open(open) if !open.is_sending => Some(open),
            _ => None,
        }
    }

    fn shows(&mut self, item: PracticeItem) {
        self.seen.push(item.item.clone());
        self.item = item;
        self.step = Step::Open(Open::default());
        self.popover = None;
        self.source = None;
        self.watch = Stopwatch::default();
    }

    fn reply(&self, place: usize) -> Option<PracticeReply> {
        let Step::Open(open) = &self.step else {
            return None;
        };
        match &self.item.asks {
            Asks::Choice { choices } if place < choices.len() => {
                Some(PracticeReply::Choice { choice: place })
            }
            Asks::Rating { .. } if open.is_flipped => {
                let recall = [Recall::Forgot, Recall::WithEffort, Recall::Easily];
                let recall = *recall.get(place)?;
                Some(PracticeReply::Rated { recall })
            }
            _ => None,
        }
    }
}

impl FlashRound {
    pub fn new(connection: Entity<Connection>, cx: &mut Context<FlashRound>) -> FlashRound {
        let this = cx.weak_entity();
        let subscriptions = vec![
            cx.observe(&connection, |round, _, cx| round.follow_the_arms(cx)),
            cx.intercept_keystrokes(move |_, _, cx| {
                let now = cx.background_executor().now();
                this.update(cx, |round, _| round.quiet.you_pressed_a_key(now))
                    .ok();
            }),
        ];
        let stop = |cx: &mut Context<FlashRound>| cx.focus_handle().tab_index(0).tab_stop(true);
        FlashRound {
            connection,
            session: None,
            is_hidden: false,
            asked_for: BTreeSet::new(),
            offer: None,
            round: None,
            skipped: (today(), Vec::new()),
            quiet: Quiet::default(),
            asking: None,
            getting: None,
            going_on: None,
            focus: stop(cx),
            start: stop(cx),
            next: stop(cx),
            _subscriptions: subscriptions,
        }
    }

    pub fn is_shown(&self) -> bool {
        let own = self.round.as_ref().map(|round| &round.session);
        let own = own.or(self.offer.as_ref().map(|offer| &offer.session));
        !self.is_hidden && own.is_some() && own == self.session.as_ref()
    }

    pub fn has_the_focus(&self, window: &Window, cx: &App) -> bool {
        self.round.is_some() && self.focus.contains_focused(window, cx)
    }

    pub fn first_stop(&self) -> Option<FocusHandle> {
        self.is_shown().then(|| match &self.round {
            Some(_) => self.focus.clone(),
            None => self.start.clone(),
        })
    }

    pub fn hides(
        &mut self,
        session: Option<&SessionId>,
        asks_you: bool,
        window: &Window,
        cx: &mut Context<FlashRound>,
    ) -> bool {
        let had_the_focus = self.has_the_focus(window, cx);
        self.you_look_at(session, asks_you, cx);
        had_the_focus && !self.is_shown()
    }

    pub fn you_look_at(
        &mut self,
        session: Option<&SessionId>,
        asks_you: bool,
        cx: &mut Context<FlashRound>,
    ) {
        self.session = session.cloned();
        self.is_hidden = asks_you;
        let now = cx.background_executor().now();
        if let Some(offer) = &mut self.offer {
            offer.watch.stops(now);
        }
        let is_shown = self.is_shown();
        if let Some(round) = &mut self.round {
            round.watch.stops(now);
            if round.arms_are_done && !is_shown {
                self.round = None;
            }
        }
        if session.is_none() {
            self.waits_for_a_quiet_moment(false, cx);
        }
    }

    pub fn is_in_front_of_you(&mut self, cx: &mut Context<FlashRound>) {
        if !self.is_shown() {
            return;
        }
        let now = cx.background_executor().now();
        if let Some(round) = &mut self.round {
            round.watch.goes_on(now);
        } else if let Some(offer) = &mut self.offer {
            offer.watch.goes_on(now);
        }
    }

    fn live<'a>(&self, session: &SessionId, cx: &'a App) -> Option<&'a LiveSession> {
        self.connection.read(cx).live_sessions().session(session)
    }

    fn at_work(&self, session: &SessionId, cx: &App) -> Option<AtWork> {
        who_works(self.live(session, cx)?.info())
    }

    fn follow_the_arms(&mut self, cx: &mut Context<FlashRound>) {
        if self.connection.read(cx).state() != LinkState::Connected {
            let had_something = self.round.take().is_some() | self.offer.take().is_some();
            self.asked_for.clear();
            self.waits_for_a_quiet_moment(false, cx);
            if had_something {
                cx.notify();
            }
            return;
        }
        let mut asked_for = std::mem::take(&mut self.asked_for);
        asked_for.retain(|session| self.at_work(session, cx).is_some());
        self.asked_for = asked_for;
        self.follow_the_offer(cx);
        let Some(round) = &self.round else { return };
        if round.arms_are_done || self.at_work(&round.session, cx).is_some() {
            return;
        }
        let is_here = self.session.as_ref() == Some(&round.session);
        if is_here && !self.is_hidden {
            self.round
                .iter_mut()
                .for_each(|round| round.arms_are_done = true);
        } else {
            self.round = None;
        }
        cx.notify();
    }

    fn seen(&mut self) -> Vec<ItemRef> {
        let today = today();
        if self.skipped.0 != today {
            self.skipped = (today, Vec::new());
        }
        let of_this_round = self.round.iter().flat_map(|round| &round.seen);
        let mut seen = self.skipped.1.clone();
        seen.extend(of_this_round.cloned());
        seen
    }

    fn get_an_item(&mut self, place: Place, window: &mut Window, cx: &mut Context<FlashRound>) {
        let params = PracticeQuickItemParams { seen: self.seen() };
        let getting = self.connection.update(cx, |connection, cx| {
            connection.quick_practice_item(params, cx)
        });
        self.getting = Some(cx.spawn_in(window, async move |round, cx| {
            let next = getting.await;
            round
                .update_in(cx, |round, window, cx| round.got(next, place, window, cx))
                .ok();
        }));
    }

    fn got(
        &mut self,
        next: Result<PracticeQuickItemResult, CallError>,
        place: Place,
        window: &mut Window,
        cx: &mut Context<FlashRound>,
    ) {
        self.getting = None;
        let item = match next {
            Ok(next) => next.item,
            Err(error) => {
                tracing::warn!(%error, "can't get the next item of a flash round");
                None
            }
        };
        let is_over = self.round.as_ref().is_some_and(|round| round.arms_are_done);
        let Some(item) = item.filter(|_| !is_over) else {
            return self.ends(window, cx);
        };
        if let Some(round) = &mut self.round {
            round.place += usize::from(place == Place::Next);
            round.shows(item);
            if self.focus.contains_focused(window, cx) {
                self.focus.focus(window, cx);
            }
        } else if let Some(offer) = self.offer.take() {
            self.begins(Round::new(offer.session, offer.items, item), window, cx);
        }
        cx.notify();
    }

    pub fn starts_with(
        &mut self,
        session: &SessionId,
        item: PracticeItem,
        window: &mut Window,
        cx: &mut Context<FlashRound>,
    ) {
        let own = self.round.as_ref();
        if own.is_none_or(|round| round.session != *session || round.arms_are_done) {
            self.offer = None;
            self.getting = None;
            self.going_on = None;
            self.begins(Round::new(session.clone(), 1, item), window, cx);
        }
    }

    fn begins(&mut self, round: Round, window: &mut Window, cx: &mut Context<FlashRound>) {
        self.round = Some(round);
        if self.is_shown() {
            self.focus.focus(window, cx);
        }
        cx.notify();
    }

    fn ends(&mut self, window: &mut Window, cx: &mut Context<FlashRound>) {
        if self.focus.contains_focused(window, cx) || self.start.is_focused(window) {
            cx.emit(BackToTheComposer);
        }
        self.round = None;
        self.offer = None;
        self.going_on = None;
        cx.notify();
    }

    fn goes_on(&mut self, window: &mut Window, cx: &mut Context<FlashRound>) {
        self.going_on = None;
        let Some(round) = &self.round else { return };
        if round.arms_are_done || round.place >= round.total {
            self.ends(window, cx);
        } else if self.getting.is_none() {
            self.get_an_item(Place::Next, window, cx);
        }
    }

    fn pick(&mut self, place: usize, window: &mut Window, cx: &mut Context<FlashRound>) {
        let now = cx.background_executor().now();
        let Some(round) = &mut self.round else { return };
        let Some(reply) = round.reply(place) else {
            return;
        };
        let seconds = round.watch.shows(now).as_secs();
        let Some(open) = round.open() else { return };
        open.is_sending = true;
        open.trouble = None;
        let item = round.item.item.clone();
        let params = PracticeAnswerParams {
            item: item.clone(),
            reply,
            seconds: u32::try_from(seconds).unwrap_or(u32::MAX),
            flash_round: Some(round.session.clone()),
        };
        let answering = self
            .connection
            .update(cx, |connection, cx| connection.answer_practice(params, cx));
        cx.spawn_in(window, async move |round, cx| {
            let answered = answering.await;
            round
                .update_in(cx, |round, window, cx| {
                    round.answered(&item, place, answered, window, cx)
                })
                .ok();
        })
        .detach();
        cx.notify();
    }

    fn answered(
        &mut self,
        item: &ItemRef,
        place: usize,
        answered: Result<PracticeAnswerResult, CallError>,
        window: &mut Window,
        cx: &mut Context<FlashRound>,
    ) {
        let Some(round) = self.round.as_mut().filter(|round| round.is_for(item)) else {
            return;
        };
        cx.notify();
        let result = match answered {
            Ok(result) => result,
            Err(error) if is_gone(&error) => {
                return if round.arms_are_done {
                    self.ends(window, cx);
                } else {
                    self.get_an_item(Place::Same, window, cx);
                };
            }
            Err(error) => {
                round.step = Step::Open(Open {
                    trouble: Some(labels::cant_save(&error.to_string())),
                    ..Open::default()
                });
                return;
            }
        };
        if result.verdict == Verdict::Rated {
            return self.goes_on(window, cx);
        }
        let is_read_out = window.is_a11y_active();
        let is_right = result.verdict == Verdict::Right;
        let waits_for_you = is_read_out || !is_right;
        round.step = Step::Answered(Box::new(Answered {
            choice: Some(place),
            result,
            waits_for_you,
        }));
        if is_read_out && self.focus.contains_focused(window, cx) {
            self.next.focus(window, cx);
        }
        if !waits_for_you {
            self.going_on = Some(cx.spawn_in(window, async move |round, cx| {
                cx.background_executor().timer(NEXT_AFTER).await;
                round
                    .update_in(cx, |round, window, cx| round.goes_on(window, cx))
                    .ok();
            }));
        }
    }

    fn stays(&mut self, cx: &mut Context<FlashRound>) {
        let Some(round) = &mut self.round else { return };
        if let Step::Answered(answered) = &mut round.step
            && !answered.waits_for_you
        {
            answered.waits_for_you = true;
            self.going_on = None;
            cx.notify();
        }
    }

    fn flips_or_goes_on(&mut self, window: &mut Window, cx: &mut Context<FlashRound>) {
        let Some(round) = &mut self.round else { return };
        match &mut round.step {
            Step::Open(open) if matches!(round.item.asks, Asks::Rating { .. }) => {
                open.is_flipped = true;
                cx.notify();
            }
            Step::Open(_) => {}
            Step::Answered(answered) if !answered.waits_for_you => self.stays(cx),
            Step::Answered(_) | Step::Aside(_) => self.goes_on(window, cx),
        }
    }

    fn skip(&mut self, window: &mut Window, cx: &mut Context<FlashRound>) {
        if self.skips_the_open_item(cx) {
            self.goes_on(window, cx);
        }
    }

    fn stop(&mut self, window: &mut Window, cx: &mut Context<FlashRound>) {
        let has_a_popover = |round: &mut Round| round.popover.take().is_some();
        if self.round.as_mut().is_some_and(has_a_popover) {
            return cx.notify();
        }
        self.skips_the_open_item(cx);
        self.ends(window, cx);
    }

    fn skips_the_open_item(&mut self, cx: &mut Context<FlashRound>) -> bool {
        let Some(round) = &mut self.round else {
            return false;
        };
        if round.open().is_none() {
            return false;
        }
        let (session, item) = (round.session.clone(), round.item.item.clone());
        self.skipped.1.push(item);
        self.is_a_skip(session, cx);
        true
    }

    fn is_a_skip(&self, session: SessionId, cx: &mut Context<FlashRound>) {
        let params = PracticeSkipParams { session };
        let skipping = self
            .connection
            .update(cx, |connection, cx| connection.skip_practice(params, cx));
        cx.background_spawn(async move {
            if let Err(error) = skipping.await {
                tracing::warn!(%error, "can't save a skip of a flash round");
            }
        })
        .detach();
    }

    fn set_aside(&mut self, to: SetAside, cx: &mut Context<FlashRound>) {
        let Some(round) = &self.round else { return };
        let item = round.item.item.clone();
        let params = PracticeSetAsideParams {
            item: item.clone(),
            to,
        };
        let setting = self.connection.update(cx, |connection, cx| {
            connection.set_practice_aside(params, cx)
        });
        cx.spawn(async move |round, cx| {
            let set = setting.await;
            round
                .update(cx, |round, cx| {
                    round.was_set_aside(&item, to, set.err(), cx)
                })
                .ok();
        })
        .detach();
    }

    fn was_set_aside(
        &mut self,
        item: &ItemRef,
        to: SetAside,
        error: Option<CallError>,
        cx: &mut Context<FlashRound>,
    ) {
        let Some(round) = self.round.as_mut().filter(|round| round.is_for(item)) else {
            return;
        };
        round.popover = None;
        match (error, to) {
            (Some(error), _) => {
                if let Some(open) = round.open() {
                    open.trouble = Some(labels::cant_save(&error.to_string()));
                }
            }
            (None, SetAside::Back { .. }) => round.step = Step::Open(Open::default()),
            (None, SetAside::Flagged | SetAside::TooHard) => round.step = Step::Aside(to),
        }
        cx.notify();
    }

    fn show_the_source(&mut self, cx: &mut Context<FlashRound>) {
        let Some(round) = &mut self.round else { return };
        cx.notify();
        if !round.item.read_this.is_empty() {
            round.popover = Some(Popover::ReadThis);
            return self.stays(cx);
        }
        match &round.item.source {
            ItemSource::Page { url } => cx.open_url(&url.clone()),
            ItemSource::Command { .. } => {}
            ItemSource::Lines { .. } => {
                round.popover = Some(Popover::Source);
                if round.source.is_none() {
                    self.read_the_source(cx);
                }
                self.stays(cx);
            }
        }
    }

    fn close_the_popover(&mut self, cx: &mut Context<FlashRound>) {
        if let Some(round) = &mut self.round {
            round.popover = None;
            cx.notify();
        }
    }

    fn read_the_source(&mut self, cx: &mut Context<FlashRound>) {
        let Some(round) = &self.round else { return };
        let item = round.item.item.clone();
        let params = PracticeSourceParams { item: item.clone() };
        let reading = self
            .connection
            .update(cx, |connection, cx| connection.practice_source(params, cx));
        cx.spawn(async move |round, cx| {
            let source = reading.await;
            round
                .update(cx, |flash, cx| {
                    if let Some(round) = flash.round.as_mut().filter(|round| round.is_for(&item)) {
                        round.source = Some(source.ok().and_then(|source| source.text));
                        cx.notify();
                    }
                })
                .ok();
        })
        .detach();
    }
}

fn is_gone(error: &CallError) -> bool {
    matches!(error, CallError::Rpc(error) if [code::NOT_FOUND, code::INVALID_REQUEST].contains(&error.code))
}

fn today() -> Date {
    ZonedDateTime::now().date()
}
