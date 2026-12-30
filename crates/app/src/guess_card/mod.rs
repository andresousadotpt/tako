pub mod cover;
mod files;
mod view;

use std::collections::{BTreeSet, HashMap};
use std::time::Duration;

use gpui::{
    App, AppContext, Context, Entity, FocusHandle, Focusable, KeyBinding, Subscription, Task,
    Window, actions,
};
use gpui_component::input::{InputEvent, InputState};
use tako_app::live_sessions::LiveSession;
use tako_protocol::guess::{
    AnswerWith, Guess, GuessAnswer, GuessReply, GuessState, GuessedFile, TaskAnswerParams,
    YES_OR_NO,
};
use tako_protocol::task::{Confidence, LoopRunState, Task as TakoTask, TaskId};
use tako_protocol::types::SessionId;

use crate::connection::Connection;
use crate::labels;
use crate::labels::guess as texts;

const KEY_CONTEXT: &str = "GuessCard";
const FIELD_CONTEXT: &str = "GuessCardField";
const SECONDS: u32 = 30;
const TICK: Duration = Duration::from_secs(1);

actions!(
    guess,
    [PickFirst, PickSecond, PickThird, PickFourth, DontKnow, Peek]
);

pub fn bind_keys(cx: &mut App) {
    let on_the_card = Some(KEY_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("1", PickFirst, on_the_card),
        KeyBinding::new("2", PickSecond, on_the_card),
        KeyBinding::new("3", PickThird, on_the_card),
        KeyBinding::new("4", PickFourth, on_the_card),
        KeyBinding::new("p", Peek, on_the_card),
        KeyBinding::new("escape", DontKnow, on_the_card),
    ]);
}

struct Asked {
    task: TaskId,
    seconds_left: u32,
    seconds_open: u32,
    choice: Option<usize>,
    files: BTreeSet<GuessedFile>,
    found: Vec<GuessedFile>,
    field: Entity<InputState>,
    is_sending: bool,
    trouble: Option<String>,
    search: Option<Task<()>>,
    _events: Subscription,
}

struct PeekNotSent {
    session: SessionId,
    task: TaskId,
    trouble: String,
}

pub struct GuessCard {
    connection: Entity<Connection>,
    session: Option<SessionId>,
    asked: Option<Asked>,
    in_other_sessions: HashMap<SessionId, Asked>,
    peek_not_sent: Option<PeekNotSent>,
    clock: Option<Task<()>>,
    focus: FocusHandle,
    was_drawn: bool,
}

impl GuessCard {
    pub fn new(connection: Entity<Connection>, cx: &mut Context<GuessCard>) -> GuessCard {
        GuessCard {
            connection,
            session: None,
            asked: None,
            in_other_sessions: HashMap::new(),
            peek_not_sent: None,
            clock: None,
            focus: cx.focus_handle().tab_index(0).tab_stop(true),
            was_drawn: false,
        }
    }

    pub fn where_you_answer(&self, cx: &App) -> FocusHandle {
        let takes_words = self
            .guess(cx)
            .is_some_and(|guess| guess.answer_with == AnswerWith::Words);
        match &self.asked {
            Some(asked) if takes_words => asked.field.focus_handle(cx),
            _ => self.focus.clone(),
        }
    }

    pub fn follow(
        &mut self,
        session: &SessionId,
        window: &mut Window,
        cx: &mut Context<GuessCard>,
    ) -> bool {
        self.go_to(session, window, cx);
        if self.live(cx).is_none() {
            return false;
        }
        let open = self.task(cx).and_then(|task| {
            let guess = task.open_guess()?;
            Some((task.task.clone(), guess.answer_with.clone()))
        });
        let Some((task, answer_with)) = open else {
            self.asked = None;
            self.clock = None;
            return false;
        };
        if self.asked.as_ref().is_some_and(|asked| asked.task == task) {
            return false;
        }
        self.asked = Some(Asked::new(task, &answer_with, window, cx));
        self.start_the_clock(window, cx);
        if answer_with == AnswerWith::Files {
            self.search(cx);
        }
        true
    }

    fn go_to(&mut self, session: &SessionId, window: &mut Window, cx: &mut Context<GuessCard>) {
        if self.session.as_ref() == Some(session) {
            return;
        }
        let asked_here = self.in_other_sessions.remove(session);
        let asked_there = std::mem::replace(&mut self.asked, asked_here);
        if let (Some(left), Some(asked)) = (self.session.replace(session.clone()), asked_there) {
            self.in_other_sessions.insert(left, asked);
        }
        self.start_the_clock(window, cx);
    }

    fn start_the_clock(&mut self, window: &mut Window, cx: &mut Context<GuessCard>) {
        self.clock = self.asked.is_some().then(|| {
            cx.spawn_in(window, async move |card, cx| {
                loop {
                    cx.background_executor().timer(TICK).await;
                    let ticked = card.update_in(cx, |card, window, cx| card.tick(window, cx));
                    if ticked.is_err() {
                        return;
                    }
                }
            })
        });
    }

    fn live<'a>(&self, cx: &'a App) -> Option<&'a LiveSession> {
        let session = self.session.as_ref()?;
        self.connection.read(cx).live_sessions().session(session)
    }

    fn task<'a>(&self, cx: &'a App) -> Option<&'a TakoTask> {
        self.live(cx)?.info().task.as_ref()
    }

    fn guess<'a>(&self, cx: &'a App) -> Option<&'a Guess> {
        let task = self.task(cx)?;
        let guess = task.guess.as_ref()?;
        let is_done = |task: &TakoTask| {
            let run = task.run.as_ref();
            run.is_none_or(|run| run.state == LoopRunState::Done) || !task.compares.is_empty()
        };
        let is_shown = match guess.state {
            GuessState::Open => true,
            GuessState::Guessed { .. } | GuessState::Gap => !is_done(task),
            GuessState::Coming | GuessState::Peeked => false,
        };
        is_shown.then_some(guess)
    }

    pub fn is_shown(&self, cx: &App) -> bool {
        self.guess(cx).is_some() || self.why_no_peek(cx).is_some()
    }

    fn why_no_peek(&self, cx: &App) -> Option<&str> {
        let not_sent = self.peek_not_sent.as_ref()?;
        let task = self.task(cx)?;
        let is_here = self.session.as_ref() == Some(&not_sent.session)
            && task.task == not_sent.task
            && task.guess.as_ref().is_some_and(Guess::is_coming);
        is_here.then_some(not_sent.trouble.as_str())
    }

    fn tick(&mut self, window: &Window, cx: &mut Context<GuessCard>) {
        let is_seen = std::mem::take(&mut self.was_drawn) && window.is_window_active();
        cx.notify();
        let Some(asked) = self.asked.as_mut().filter(|asked| !asked.is_sending) else {
            return;
        };
        if !is_seen {
            return;
        }
        asked.seconds_open += 1;
        asked.seconds_left = asked.seconds_left.saturating_sub(1);
        if asked.seconds_left == 0 {
            self.reply(GuessReply::DontKnow, cx);
        }
    }

    fn you_did_something(&mut self, cx: &mut Context<GuessCard>) {
        if let Some(asked) = &mut self.asked {
            asked.seconds_left = SECONDS;
            asked.trouble = None;
        }
        cx.notify();
    }

    fn field_changed(&mut self, cx: &mut Context<GuessCard>) {
        self.you_did_something(cx);
        let asks_for_files = self
            .guess(cx)
            .is_some_and(|guess| guess.answer_with == AnswerWith::Files);
        if asks_for_files {
            self.search(cx);
        }
    }

    fn pick(&mut self, place: usize, window: &mut Window, cx: &mut Context<GuessCard>) {
        let Some(guess) = self.guess(cx) else {
            return;
        };
        let (last, something_else) = match &guess.answer_with {
            AnswerWith::Choice { choices } => (choices.len(), Some(choices.len())),
            AnswerWith::YesOrNo => (YES_OR_NO.len() - 1, None),
            AnswerWith::Words | AnswerWith::Files => return,
        };
        if place > last {
            return;
        }
        self.you_did_something(cx);
        if let Some(asked) = &mut self.asked {
            asked.choice = Some(place);
            if Some(place) == something_else {
                asked.field.update(cx, |field, cx| field.focus(window, cx));
            } else {
                self.focus.focus(window, cx);
            }
        }
    }

    fn answer(&self, cx: &App) -> Option<GuessAnswer> {
        let asked = self.asked.as_ref()?;
        let words = || {
            let text = asked.field.read(cx).value().trim().to_string();
            (!text.is_empty()).then_some(GuessAnswer::Words { text })
        };
        match &self.guess(cx)?.answer_with {
            AnswerWith::Words => words(),
            AnswerWith::Choice { choices } => match asked.choice? {
                choice if choice < choices.len() => Some(GuessAnswer::Choice { choice }),
                _ => words(),
            },
            AnswerWith::YesOrNo => asked.choice.map(|choice| GuessAnswer::Choice { choice }),
            AnswerWith::Files => {
                let files: Vec<GuessedFile> = asked.files.iter().cloned().collect();
                (!files.is_empty()).then_some(GuessAnswer::Files { files })
            }
        }
    }

    fn say_how_sure(&mut self, confidence: Confidence, cx: &mut Context<GuessCard>) {
        if let Some(answer) = self.answer(cx) {
            self.reply(GuessReply::Guess { answer, confidence }, cx);
        }
    }

    pub fn peek(&mut self, cx: &mut Context<GuessCard>) {
        if self.asked.is_some() {
            self.reply(GuessReply::Peek, cx);
        } else {
            self.peek_before_the_question(cx);
        }
    }

    fn peek_before_the_question(&mut self, cx: &mut Context<GuessCard>) {
        let (Some(session), Some(task)) = (self.session.clone(), self.task(cx)) else {
            return;
        };
        let task = task.task.clone();
        let params = TaskAnswerParams {
            session: session.clone(),
            task: task.clone(),
            reply: GuessReply::Peek,
            seconds: 0,
        };
        let sending = self
            .connection
            .update(cx, |connection, cx| connection.answer_guess(params, cx));
        self.peek_not_sent = None;
        cx.notify();
        cx.spawn(async move |card, cx| {
            let Err(error) = sending.await else {
                return;
            };
            card.update(cx, |card, cx| {
                card.peek_not_sent = Some(PeekNotSent {
                    session,
                    task,
                    trouble: not_sent(&error.to_string()),
                });
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn reply(&mut self, reply: GuessReply, cx: &mut Context<GuessCard>) {
        let Some(session) = self.session.clone() else {
            return;
        };
        let Some(asked) = self.asked.as_mut().filter(|asked| !asked.is_sending) else {
            return;
        };
        asked.is_sending = true;
        asked.trouble = None;
        let task = asked.task.clone();
        let params = TaskAnswerParams {
            session,
            task: task.clone(),
            reply,
            seconds: asked.seconds_open,
        };
        let sending = self
            .connection
            .update(cx, |connection, cx| connection.answer_guess(params, cx));
        cx.notify();
        cx.spawn(async move |card, cx| {
            let Err(error) = sending.await else {
                return;
            };
            card.update(cx, |card, cx| {
                if let Some(asked) = card.asked.as_mut().filter(|asked| asked.task == task) {
                    asked.is_sending = false;
                    asked.seconds_left = SECONDS;
                    asked.trouble = Some(not_sent(&error.to_string()));
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

fn not_sent(why: &str) -> String {
    labels::task::tako_couldnt(texts::SEND_YOUR_GUESS, why)
}

impl Asked {
    fn new(
        task: TaskId,
        answer_with: &AnswerWith,
        window: &mut Window,
        cx: &mut Context<GuessCard>,
    ) -> Asked {
        let placeholder = match answer_with {
            AnswerWith::Files => texts::SEARCH_FILES,
            AnswerWith::Words | AnswerWith::Choice { .. } | AnswerWith::YesOrNo => {
                texts::IN_YOUR_OWN_WORDS
            }
        };
        let field = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let events = cx.subscribe(&field, |card, _, event, cx| match event {
            InputEvent::Change => card.field_changed(cx),
            InputEvent::Focus | InputEvent::Blur => cx.notify(),
            InputEvent::PressEnter { .. } => {}
        });
        Asked {
            task,
            seconds_left: SECONDS,
            seconds_open: 0,
            choice: None,
            files: BTreeSet::new(),
            found: Vec::new(),
            field,
            is_sending: false,
            trouble: None,
            search: None,
            _events: events,
        }
    }
}
