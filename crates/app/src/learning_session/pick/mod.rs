mod view;

use std::time::Duration;

use gpui::{
    App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, KeyBinding,
    Subscription, Task, Window, actions,
};
use gpui_component::input::{InputEvent, InputState};
use tako_protocol::learning_session::{
    Learn, LearningSuggestParams, MINUTES, Suggestion, Topic, WhySuggested,
};
use tako_protocol::types::SessionId;

use crate::connection::Connection;
use crate::labels::learning_session as texts;

const KEY_CONTEXT: &str = "PickATopic";
const FIELD_CONTEXT: &str = "NameATopic";
const AFTER_THE_LAST_KEY: Duration = Duration::from_millis(200);

actions!(
    pick_a_topic,
    [
        PickFirst,
        PickSecond,
        PickThird,
        PickFourth,
        PickFifth,
        StartToLearn,
        CloseThePick
    ]
);

pub fn bind_keys(cx: &mut App) {
    let on_the_card = Some(KEY_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("1", PickFirst, on_the_card),
        KeyBinding::new("2", PickSecond, on_the_card),
        KeyBinding::new("3", PickThird, on_the_card),
        KeyBinding::new("4", PickFourth, on_the_card),
        KeyBinding::new("5", PickFifth, on_the_card),
        KeyBinding::new("enter", StartToLearn, on_the_card),
        KeyBinding::new("escape", CloseThePick, on_the_card),
    ]);
}

pub enum PickEvent {
    Start { learn: Learn, agent: Option<String> },
    Closed,
}

struct Open {
    session: SessionId,
    agent: Option<String>,
    has_a_repo: bool,
    rows: Vec<Suggestion>,
    inside: Vec<Suggestion>,
    picked: Option<usize>,
    minutes: u32,
    is_starting: bool,
    trouble: Option<String>,
}

pub struct PickCard {
    connection: Entity<Connection>,
    open: Option<Open>,
    field: Entity<InputState>,
    asking: Option<Task<()>>,
    focus: FocusHandle,
    _typing: Subscription,
}

impl EventEmitter<PickEvent> for PickCard {}

impl Open {
    fn shown(&self) -> &[Suggestion] {
        if self.inside.is_empty() {
            &self.rows
        } else {
            &self.inside
        }
    }

    fn picked(&self) -> Option<&Suggestion> {
        self.shown().get(self.picked?)
    }
}

impl PickCard {
    pub fn new(
        connection: Entity<Connection>,
        window: &mut Window,
        cx: &mut Context<PickCard>,
    ) -> PickCard {
        let field = cx.new(|cx| InputState::new(window, cx).placeholder(texts::NAME_A_TOPIC));
        let typing = cx.subscribe_in(&field, window, |card, _, event, window, cx| match event {
            InputEvent::PressEnter { .. } => card.start(cx),
            InputEvent::Change => card.you_typed(window, cx),
            InputEvent::Focus | InputEvent::Blur => cx.notify(),
        });
        PickCard {
            connection,
            open: None,
            field,
            asking: None,
            focus: cx.focus_handle().tab_index(0).tab_stop(true),
            _typing: typing,
        }
    }

    pub fn is_open_in(&self, session: Option<&SessionId>) -> bool {
        self.open.as_ref().map(|open| &open.session) == session && session.is_some()
    }

    pub fn open(
        &mut self,
        session: SessionId,
        agent: Option<String>,
        window: &mut Window,
        cx: &mut Context<PickCard>,
    ) {
        let sessions = self.connection.read(cx).live_sessions();
        let info = sessions.session(&session).map(|live| live.info());
        let has_a_repo = info.is_some_and(|info| info.your_folders().next().is_some());
        self.open = Some(Open {
            session,
            agent,
            has_a_repo,
            rows: Vec::new(),
            inside: Vec::new(),
            picked: None,
            minutes: MINUTES[0],
            is_starting: false,
            trouble: None,
        });
        self.field
            .update(cx, |field, cx| field.set_value("", window, cx));
        self.focus.focus(window, cx);
        self.asking = Some(self.ask(None, window, cx));
        cx.notify();
    }

    fn close(&mut self, cx: &mut Context<PickCard>) {
        self.open = None;
        self.asking = None;
        cx.emit(PickEvent::Closed);
        cx.notify();
    }

    fn ask(
        &self,
        path: Option<String>,
        window: &mut Window,
        cx: &mut Context<PickCard>,
    ) -> Task<()> {
        let Some(session) = self.open.as_ref().map(|open| open.session.clone()) else {
            return Task::ready(());
        };
        let is_inside = path.is_some();
        let params = LearningSuggestParams { session, path };
        let asking = self
            .connection
            .update(cx, |connection, cx| connection.suggest_learning(params, cx));
        cx.spawn_in(window, async move |card, cx| {
            let suggested = asking.await;
            card.update_in(cx, |card, window, cx| {
                let rows = suggested.map(|found| found.rows);
                match rows {
                    Ok(rows) if is_inside => card.show_what_is_inside(rows, cx),
                    Ok(rows) => card.show_the_rows(rows, window, cx),
                    Err(error) => {
                        card.say(texts::cant_suggest(&error.to_string()));
                        card.show_the_rows(Vec::new(), window, cx);
                    }
                }
            })
            .ok();
        })
    }

    fn say(&mut self, trouble: String) {
        if let Some(open) = &mut self.open {
            open.trouble = Some(trouble);
        }
    }

    fn show_the_rows(
        &mut self,
        rows: Vec<Suggestion>,
        window: &mut Window,
        cx: &mut Context<PickCard>,
    ) {
        let has_typed = !self.typed(cx).is_empty();
        let Some(open) = &mut self.open else {
            return;
        };
        let (placeholder, picked) = if rows.is_empty() {
            (texts::NAME_A_TOPIC, None)
        } else {
            (texts::OR_NAME_A_TOPIC, Some(0))
        };
        open.rows = rows;
        open.picked = picked.filter(|_| !has_typed);
        let is_empty = open.rows.is_empty();
        self.field.update(cx, |field, cx| {
            field.set_placeholder(placeholder, window, cx);
        });
        if is_empty && self.focus.is_focused(window) {
            self.field.focus_handle(cx).focus(window, cx);
        }
        cx.notify();
    }

    fn show_what_is_inside(&mut self, rows: Vec<Suggestion>, cx: &mut Context<PickCard>) {
        if let Some(open) = &mut self.open {
            open.inside = rows;
            open.picked = None;
        }
        cx.notify();
    }

    fn typed(&self, cx: &App) -> String {
        self.field.read(cx).value().trim().to_string()
    }

    fn you_typed(&mut self, window: &mut Window, cx: &mut Context<PickCard>) {
        let typed = self.typed(cx);
        let Some(open) = &mut self.open else {
            return;
        };
        open.trouble = None;
        open.picked = None;
        if typed.is_empty() {
            open.inside.clear();
            open.picked = (!open.rows.is_empty()).then_some(0);
            self.asking = None;
            return cx.notify();
        }
        self.asking = Some(cx.spawn_in(window, async move |card, cx| {
            cx.background_executor().timer(AFTER_THE_LAST_KEY).await;
            let asking = card.update_in(cx, |card, window, cx| card.ask(Some(typed), window, cx));
            if let Ok(asking) = asking {
                asking.await;
            }
        }));
        cx.notify();
    }

    fn pick(&mut self, place: usize, window: &mut Window, cx: &mut Context<PickCard>) {
        let Some(open) = self.open.as_mut().filter(|own| !own.is_starting) else {
            return;
        };
        if place < open.shown().len() {
            open.picked = Some(place);
            self.focus.focus(window, cx);
            cx.notify();
        }
    }

    fn take(&mut self, minutes: u32, cx: &mut Context<PickCard>) {
        if let Some(open) = &mut self.open {
            open.minutes = minutes;
        }
        cx.notify();
    }

    fn what_to_learn(&self, cx: &App) -> Option<Learn> {
        let open = self.open.as_ref().filter(|own| !own.is_starting)?;
        let (topic, why) = match open.picked() {
            Some(row) => (row.topic.clone(), Some(row.why.clone())),
            None => {
                let name = self.typed(cx);
                let is_named = !name.is_empty();
                (is_named.then(|| just_named(name))?, None)
            }
        };
        Some(Learn {
            topic,
            why,
            minutes: open.minutes,
        })
    }

    fn start(&mut self, cx: &mut Context<PickCard>) {
        let Some(learn) = self.what_to_learn(cx) else {
            return;
        };
        let Some(open) = &mut self.open else {
            return;
        };
        open.is_starting = true;
        open.trouble = None;
        let agent = open.agent.clone();
        cx.emit(PickEvent::Start { learn, agent });
        cx.notify();
    }

    pub fn has_started(
        &mut self,
        session: &SessionId,
        result: Result<(), String>,
        cx: &mut Context<PickCard>,
    ) {
        if !self.is_open_in(Some(session)) {
            return;
        }
        match result {
            Ok(()) => self.close(cx),
            Err(error) => {
                if let Some(open) = &mut self.open {
                    open.is_starting = false;
                }
                self.say(texts::cant_start(&error));
                cx.notify();
            }
        }
    }

    fn dismiss(&mut self, window: &mut Window, cx: &mut Context<PickCard>) {
        let Some(open) = &self.open else {
            return;
        };
        let note = open.shown().iter().find_map(|row| match &row.why {
            WhySuggested::StillUnclear { note, .. } => Some(note.clone()),
            _ => None,
        });
        let (Some(note), session) = (note, open.session.clone()) else {
            return;
        };
        let dismissing = self
            .connection
            .update(cx, |connection, cx| connection.dismiss_learning(note, cx));
        cx.spawn_in(window, async move |card, cx| {
            let dismissed = dismissing.await;
            card.update_in(cx, |card, window, cx| {
                if !card.is_open_in(Some(&session)) {
                    return;
                }
                match dismissed {
                    Ok(_) => card.asking = Some(card.ask(None, window, cx)),
                    Err(error) => card.say(texts::cant_dismiss(&error.to_string())),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

fn just_named(name: String) -> Topic {
    Topic {
        name,
        repo: None,
        files: Vec::new(),
        concepts: Vec::new(),
    }
}
