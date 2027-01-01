mod card;
mod drill;
mod filter;
mod footer;
pub mod in_a_session;
mod lines;
pub mod popover;
#[cfg(test)]
mod preview_steps;
pub mod rows;
mod test_run;
mod view;

use std::time::Instant;

use gpui::{
    AnyWindowHandle, App, AppContext, Context, Entity, FocusHandle, Focusable, KeyBinding,
    Subscription, Task, Window, actions,
};
use gpui_component::input::{InputEvent, InputState, TextareaState};
use jiff::ZonedDateTime;
use jiff::civil::Date;
use tako_protocol::CallError;
use tako_protocol::practice::{
    Asks, ItemRef, ItemSource, PracticeAnswerParams, PracticeAnswerResult, PracticeItem,
    PracticeListResult, PracticeReply, PracticeSetAsideParams, PracticeSourceParams, Recall,
    SetAside, ShownGap, Verdict,
};
use tako_protocol::storage::RepoId;

use self::drill::Drills;
use crate::connection::{Connection, ConnectionEvent};
use crate::labels;
use crate::labels::practice as texts;
use crate::link_state::LinkState;

pub const DRILLS_SETTING: &str = "no_ai_drills";
const KEY_CONTEXT: &str = "PracticeCard";
const FIELD_CONTEXT: &str = "PracticeCardField";
const LINE_CONTEXT: &str = "PracticeLine";
const LONGEST_ANSWER: u64 = 10 * 60;
const FEWEST_LINES: usize = 2;
const MOST_LINES: usize = 5;

actions!(
    practice,
    [
        Flip,
        PickFirst,
        PickSecond,
        PickThird,
        PickFourth,
        MoveLineUp,
        MoveLineDown,
        ClosePopover
    ]
);

pub fn bind_keys(cx: &mut App) {
    let on_a_card = Some(KEY_CONTEXT);
    let on_a_line = Some(LINE_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("space", Flip, on_a_card),
        KeyBinding::new("1", PickFirst, on_a_card),
        KeyBinding::new("2", PickSecond, on_a_card),
        KeyBinding::new("3", PickThird, on_a_card),
        KeyBinding::new("4", PickFourth, on_a_card),
        KeyBinding::new("escape", ClosePopover, on_a_card),
        KeyBinding::new("alt-up", MoveLineUp, on_a_line),
        KeyBinding::new("alt-down", MoveLineDown, on_a_line),
    ]);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Popover {
    ReadThis,
    Source,
}

struct Open {
    is_flipped: bool,
    lines: Vec<Line>,
    field: Option<Field>,
    is_sending: bool,
    trouble: Option<String>,
    compared: Option<Answered>,
    _events: Option<Subscription>,
}

#[derive(Clone)]
enum Field {
    Words(Entity<TextareaState>),
    Gap(Entity<InputState>),
}

#[derive(Clone)]
struct Line {
    was: usize,
    text: String,
    focus: FocusHandle,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Answered {
    reply: PracticeReply,
    result: PracticeAnswerResult,
}

impl Answered {
    fn then_rated(self, rated: PracticeAnswerResult) -> Answered {
        Answered {
            reply: self.reply,
            result: PracticeAnswerResult {
                verdict: rated.verdict,
                comes_back: rated.comes_back,
                ..self.result
            },
        }
    }
}

enum Stage {
    Open(Box<Open>),
    Done(Box<Answered>),
    Aside(SetAside),
}

struct Card {
    item: PracticeItem,
    stage: Stage,
    focus: FocusHandle,
    popover: Option<Popover>,
    source: Option<Option<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Show {
    AllRepos,
    Only(Option<RepoId>),
}

pub struct PracticePage {
    window: AnyWindowHandle,
    connection: Entity<Connection>,
    cards: Vec<Card>,
    list: PracticeListResult,
    ready: usize,
    show: Show,
    filter_is_open: bool,
    is_open: bool,
    has_list: bool,
    cant_list: Option<String>,
    asked: Option<(u64, Date)>,
    answering_since: Instant,
    dragged_line: Option<(ItemRef, usize)>,
    drills: Drills,
    reading: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl Card {
    fn new(item: PracticeItem, window: &mut Window, cx: &mut Context<PracticePage>) -> Card {
        let stage = Stage::Open(Box::new(Open::new(&item, window, cx)));
        Card {
            item,
            stage,
            focus: cx.focus_handle().tab_index(0).tab_stop(true),
            popover: None,
            source: None,
        }
    }

    fn what_opens(&self, asked_for: Popover) -> Popover {
        if self.item.read_this.is_empty() {
            Popover::Source
        } else {
            asked_for
        }
    }

    fn is_open(&self) -> bool {
        matches!(self.stage, Stage::Open(_))
    }

    fn open(&mut self) -> Option<&mut Open> {
        match &mut self.stage {
            Stage::Open(open) => Some(open),
            Stage::Done(_) | Stage::Aside(_) => None,
        }
    }

    fn you_started(&self) -> bool {
        match &self.stage {
            Stage::Open(open) => open.is_flipped || open.is_sending || open.compared.is_some(),
            Stage::Done(_) | Stage::Aside(_) => true,
        }
    }
}

impl Field {
    fn text(&self, cx: &App) -> String {
        let text = match self {
            Field::Words(field) => field.read(cx).value(),
            Field::Gap(field) => field.read(cx).value(),
        };
        text.trim().to_string()
    }
}

fn words_field(
    item: &ItemRef,
    window: &mut Window,
    cx: &mut Context<PracticePage>,
) -> (Entity<TextareaState>, Subscription) {
    let field = cx.new(|cx| {
        TextareaState::new(window, cx)
            .auto_grow(FEWEST_LINES, MOST_LINES)
            .placeholder(texts::YOUR_WORDS)
    });
    let item = item.clone();
    let events = cx.subscribe_in(&field, window, move |page, _, event, window, cx| {
        let sends = matches!(
            event,
            InputEvent::PressEnter {
                secondary: true,
                ..
            }
        );
        if sends {
            page.check(&item, window, cx);
        }
        cx.notify();
    });
    (field, events)
}

fn gap_field(
    item: &ItemRef,
    window: &mut Window,
    cx: &mut Context<PracticePage>,
) -> (Entity<InputState>, Subscription) {
    let field = cx.new(|cx| InputState::new(window, cx));
    let item = item.clone();
    let events = cx.subscribe_in(&field, window, move |page, _, event, window, cx| {
        if matches!(event, InputEvent::PressEnter { .. }) {
            page.check(&item, window, cx);
        }
        cx.notify();
    });
    (field, events)
}

impl Open {
    fn new(item: &PracticeItem, window: &mut Window, cx: &mut Context<PracticePage>) -> Open {
        let (field, events) = match &item.asks {
            Asks::Words => {
                let (field, events) = words_field(&item.item, window, cx);
                (Some(Field::Words(field)), Some(events))
            }
            Asks::Gap { .. } => {
                let (field, events) = gap_field(&item.item, window, cx);
                (Some(Field::Gap(field)), Some(events))
            }
            Asks::Rating { .. } | Asks::Choice { .. } | Asks::Order { .. } | Asks::Drill { .. } => {
                (None, None)
            }
        };
        let lines = match &item.asks {
            Asks::Order { lines } => lines.as_slice(),
            _ => &[],
        };
        let lines = lines.iter().enumerate().map(|(was, text)| Line {
            was,
            text: text.clone(),
            focus: cx.focus_handle().tab_index(0).tab_stop(true),
        });
        Open {
            is_flipped: false,
            lines: lines.collect(),
            field,
            is_sending: false,
            trouble: None,
            compared: None,
            _events: events,
        }
    }

    fn reply(&self, item: &PracticeItem, cx: &App) -> Option<PracticeReply> {
        let typed = || {
            let text = self.field.as_ref()?.text(cx);
            (!text.is_empty()).then_some(text)
        };
        match &item.asks {
            Asks::Words => Some(PracticeReply::Words { text: typed()? }),
            Asks::Gap { command } => Some(PracticeReply::Gap {
                text: typed()?,
                shown: ShownGap {
                    code: item.code.clone()?,
                    command: command.clone(),
                },
            }),
            Asks::Order { .. } => Some(PracticeReply::Order {
                lines: self.lines.iter().map(|line| line.text.clone()).collect(),
            }),
            Asks::Rating { .. } | Asks::Choice { .. } | Asks::Drill { .. } => None,
        }
    }

    fn can_rate(&self, asks: &Asks) -> bool {
        let is_a_flipped_card = self.is_flipped && matches!(asks, Asks::Rating { .. });
        !self.is_sending && (is_a_flipped_card || self.compared.is_some())
    }
}

impl PracticePage {
    pub fn new(
        connection: Entity<Connection>,
        window: &mut Window,
        cx: &mut Context<PracticePage>,
    ) -> PracticePage {
        let subscriptions = vec![
            cx.observe(&connection, |page, _, cx| page.read(cx)),
            cx.subscribe(&connection, |page, _, event, cx| {
                if let ConnectionEvent::PracticeChanged(changed) = event {
                    page.ready = changed.ready;
                    cx.notify();
                    if page.is_open {
                        page.read_again(cx);
                    }
                }
            }),
            cx.observe_window_activation(window, |page, window, cx| {
                if window.is_window_active() {
                    page.read(cx);
                }
            }),
        ];
        PracticePage::with(Vec::new(), connection, window, subscriptions)
    }

    fn with(
        cards: Vec<Card>,
        connection: Entity<Connection>,
        window: &Window,
        subscriptions: Vec<Subscription>,
    ) -> PracticePage {
        PracticePage {
            window: window.window_handle(),
            connection,
            cards,
            list: PracticeListResult::default(),
            ready: 0,
            show: Show::AllRepos,
            filter_is_open: false,
            is_open: false,
            has_list: false,
            cant_list: None,
            asked: None,
            answering_since: Instant::now(),
            dragged_line: None,
            drills: Drills::default(),
            reading: Task::ready(()),
            _subscriptions: subscriptions,
        }
    }

    pub fn ready(&self) -> usize {
        self.ready
    }

    pub fn open(&mut self, cx: &mut Context<PracticePage>) {
        if self.is_open {
            return;
        }
        self.is_open = true;
        self.answering_since = Instant::now();
        self.cards.clear();
        self.read_again(cx);
    }

    pub fn close(&mut self, cx: &mut Context<PracticePage>) {
        self.close_the_drills(cx);
        self.is_open = false;
        self.filter_is_open = false;
        self.show = Show::AllRepos;
        self.cards.clear();
    }

    fn read(&mut self, cx: &mut Context<PracticePage>) {
        let connection = self.connection.read(cx);
        if connection.state() != LinkState::Connected {
            return;
        }
        let asked = Some((connection.generation(), today()));
        if self.asked != asked {
            self.asked = asked;
            self.read_again(cx);
        }
    }

    fn read_again(&mut self, cx: &mut Context<PracticePage>) {
        let listing = self
            .connection
            .update(cx, |connection, cx| connection.list_practice(cx));
        let window = self.window;
        self.reading = cx.spawn(async move |page, cx| {
            let listed = listing.await;
            cx.update_window(window, |_, window, cx| {
                page.update(cx, |page, cx| page.listed(listed, window, cx))
            })
            .ok();
        });
    }

    fn listed(
        &mut self,
        listed: Result<PracticeListResult, CallError>,
        window: &mut Window,
        cx: &mut Context<PracticePage>,
    ) {
        match listed {
            Ok(list) => {
                self.ready = list.ready.len();
                self.has_list = true;
                self.cant_list = None;
                if self.is_open {
                    self.lay_out(&list.ready, window, cx);
                }
                self.list = list;
            }
            Err(CallError::Closed) => {}
            Err(error) => self.cant_list = Some(texts::cant_list(&error.to_string())),
        }
        cx.notify();
    }

    fn lay_out(
        &mut self,
        ready: &[PracticeItem],
        window: &mut Window,
        cx: &mut Context<PracticePage>,
    ) {
        let is_first = self.cards.is_empty();
        self.drills.forget_the_changed(ready);
        let drills = &self.drills;
        self.cards.retain(|card| {
            card.you_started() || drills.has(&card.item) || ready.contains(&card.item)
        });
        for item in ready {
            if !self.cards.iter().any(|card| card.item.item == item.item) {
                self.cards.push(Card::new(item.clone(), window, cx));
            }
        }
        if let Some(first) = self.cards.first().filter(|_| is_first) {
            first.focus.focus(window, cx);
        }
    }

    fn card(&mut self, item: &ItemRef) -> Option<&mut Card> {
        self.cards.iter_mut().find(|card| card.item.item == *item)
    }

    fn flip(&mut self, item: &ItemRef, cx: &mut Context<PracticePage>) {
        let Some(card) = self.card(item) else { return };
        if !matches!(card.item.asks, Asks::Rating { .. }) {
            return;
        }
        if let Some(open) = card.open().filter(|open| !open.is_sending) {
            open.is_flipped = !open.is_flipped;
            cx.notify();
        }
    }

    fn pick(
        &mut self,
        item: &ItemRef,
        place: usize,
        window: &mut Window,
        cx: &mut Context<PracticePage>,
    ) {
        let Some(card) = self.card(item) else { return };
        let Stage::Open(open) = &card.stage else {
            return;
        };
        let reply = match &card.item.asks {
            asks if open.can_rate(asks) => {
                let recall = [Recall::Forgot, Recall::WithEffort, Recall::Easily];
                let recall = recall.get(place).copied();
                recall.map(|recall| PracticeReply::Rated { recall })
            }
            Asks::Choice { choices } if place < choices.len() => {
                Some(PracticeReply::Choice { choice: place })
            }
            _ => None,
        };
        if let Some(reply) = reply {
            self.send(item, reply, window, cx);
        }
    }

    fn check(&mut self, item: &ItemRef, window: &mut Window, cx: &mut Context<PracticePage>) {
        let card = self.cards.iter().find(|card| card.item.item == *item);
        let reply = card.and_then(|card| match &card.stage {
            Stage::Open(open) if open.compared.is_none() => open.reply(&card.item, cx),
            _ => None,
        });
        if let Some(reply) = reply {
            self.send(item, reply, window, cx);
        }
    }

    fn send(
        &mut self,
        item: &ItemRef,
        reply: PracticeReply,
        window: &mut Window,
        cx: &mut Context<PracticePage>,
    ) {
        let seconds = self.answering_since.elapsed().as_secs().min(LONGEST_ANSWER);
        let Some(open) = self.card(item).and_then(Card::open) else {
            return;
        };
        if open.is_sending {
            return;
        }
        open.is_sending = true;
        open.trouble = None;
        let params = PracticeAnswerParams {
            item: item.clone(),
            reply: reply.clone(),
            seconds: u32::try_from(seconds).unwrap_or_default(),
            flash_round: None,
        };
        let answering = self
            .connection
            .update(cx, |connection, cx| connection.answer_practice(params, cx));
        let item = item.clone();
        cx.spawn_in(window, async move |page, cx| {
            let answered = answering.await;
            page.update_in(cx, |page, window, cx| {
                page.answered(&item, reply, answered, window, cx)
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn answered(
        &mut self,
        item: &ItemRef,
        reply: PracticeReply,
        answered: Result<PracticeAnswerResult, CallError>,
        window: &mut Window,
        cx: &mut Context<PracticePage>,
    ) {
        let Some(card) = self.card(item) else { return };
        let focus = card.focus.clone();
        let Some(open) = card.open() else { return };
        open.is_sending = false;
        cx.notify();
        let result = match answered {
            Ok(result) => result,
            Err(error) => {
                open.trouble = Some(couldnt(&error));
                self.read_again(cx);
                return;
            }
        };
        if matches!(result.verdict, Verdict::RateYourself { .. }) {
            open.compared = Some(Answered { reply, result });
            focus.focus(window, cx);
            return;
        }
        let answered = match open.compared.take() {
            Some(compared) => compared.then_rated(result),
            None => Answered { reply, result },
        };
        card.stage = Stage::Done(Box::new(answered));
        self.answering_since = Instant::now();
        self.go_to_the_next_card(item, window, cx);
    }

    fn go_to_the_next_card(
        &self,
        item: &ItemRef,
        window: &mut Window,
        cx: &mut Context<PracticePage>,
    ) {
        let at = self.cards.iter().position(|card| card.item.item == *item);
        let after = self.cards.iter().skip(at.map_or(0, |at| at + 1));
        let next = after
            .filter(|card| self.shows(card))
            .find(|card| card.is_open());
        if let Some(next) = next {
            next.focus.focus(window, cx);
        }
    }

    fn set_aside(&mut self, item: &ItemRef, to: SetAside, cx: &mut Context<PracticePage>) {
        let params = PracticeSetAsideParams {
            item: item.clone(),
            to,
        };
        let setting = self.connection.update(cx, |connection, cx| {
            connection.set_practice_aside(params, cx)
        });
        let item = item.clone();
        cx.spawn(async move |page, cx| {
            let set = setting.await;
            page.update(cx, |page, cx| page.was_set_aside(&item, to, set.err(), cx))
                .ok();
        })
        .detach();
    }

    fn was_set_aside(
        &mut self,
        item: &ItemRef,
        to: SetAside,
        error: Option<CallError>,
        cx: &mut Context<PracticePage>,
    ) {
        cx.notify();
        let Some(card) = self.card(item) else { return };
        match (error, to) {
            (Some(error), _) => {
                if let Some(open) = card.open() {
                    open.trouble = Some(couldnt(&error));
                }
            }
            (None, SetAside::Back { .. }) => {
                self.cards.retain(|card| card.item.item != *item);
            }
            (None, SetAside::Flagged | SetAside::TooHard) => {
                card.popover = None;
                card.stage = Stage::Aside(to);
            }
        }
    }

    fn show_popover(&mut self, item: &ItemRef, popover: Popover, cx: &mut Context<PracticePage>) {
        self.close_popovers(cx);
        let Some(card) = self.card(item) else { return };
        let popover = match (&card.item.source, card.what_opens(popover)) {
            (_, Popover::ReadThis) => Popover::ReadThis,
            (ItemSource::Page { url }, _) => {
                let url = url.clone();
                return cx.open_url(&url);
            }
            (ItemSource::Command { .. }, _) => return,
            (ItemSource::Lines { .. }, _) => Popover::Source,
        };
        card.popover = Some(popover);
        if popover == Popover::Source && card.source.is_none() {
            self.read_the_source(item, cx);
        }
        cx.notify();
    }

    fn read_the_source(&mut self, item: &ItemRef, cx: &mut Context<PracticePage>) {
        let params = PracticeSourceParams { item: item.clone() };
        let reading = self
            .connection
            .update(cx, |connection, cx| connection.practice_source(params, cx));
        let item = item.clone();
        cx.spawn(async move |page, cx| {
            let source = reading.await;
            page.update(cx, |page, cx| {
                if let Some(card) = page.card(&item) {
                    card.source = Some(source.ok().and_then(|source| source.text));
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn show_the_filter(&mut self, cx: &mut Context<PracticePage>) {
        self.close_popovers(cx);
        self.filter_is_open = true;
    }

    fn close_popovers(&mut self, cx: &mut Context<PracticePage>) {
        for card in &mut self.cards {
            card.popover = None;
        }
        self.filter_is_open = false;
        cx.notify();
    }

    fn shows(&self, card: &Card) -> bool {
        match &self.show {
            Show::AllRepos => true,
            Show::Only(repo) => card.item.item.repo == *repo,
        }
    }
}

impl Focusable for PracticePage {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        let first = self.cards.iter().find(|card| self.shows(card));
        first.map_or_else(|| cx.focus_handle(), |card| card.focus.clone())
    }
}

fn couldnt(error: &CallError) -> String {
    labels::task::tako_couldnt(texts::SAVE_YOUR_ANSWER, &error.to_string())
}

pub fn today() -> Date {
    ZonedDateTime::now().date()
}
