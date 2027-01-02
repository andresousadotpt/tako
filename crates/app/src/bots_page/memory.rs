mod history;
mod known;
mod labels;
mod review;
mod waiting;

use gpui::{AppContext, Context, Entity, Task, Window};
use gpui_component::input::{InputState, TextareaState};
use tako_protocol::CallError;
use tako_protocol::bot::setup::{ChangeFactParams, ForgetFactParams};
use tako_protocol::bot::{
    BotId, BotMemory, DropFactParams, KeepFactParams, KnownFact, UndoMemoryParams, WaitingFact,
};

use self::history::HistoryMenu;
use super::BotsPage;
use super::labels::cant_do;
use super::tabs::BotTab;

const FEWEST_LINES: usize = 2;
const MOST_LINES: usize = 12;

#[derive(Default)]
pub(super) struct Memory {
    pub of_all: BotMemory,
    of_one: Option<(BotId, BotMemory)>,
    cant_read: Option<String>,
    writing: Option<Writing>,
    trouble: Option<(About, String)>,
    only: Option<BotId>,
    menu: Option<HistoryMenu>,
    reading_all: Option<Task<()>>,
    reading_one: Option<Task<()>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum About {
    Waiting(BotId, String),
    Known(BotId, String),
    Change(BotId, String),
}

struct Writing {
    about: About,
    description: Entity<InputState>,
    text: Entity<TextareaState>,
}

impl Memory {
    pub fn waiting_for(&self, bot: &BotId) -> usize {
        let waiting = self.of_all.waiting.iter();
        waiting.filter(|fact| fact.bot == *bot).count()
    }

    pub fn close(&mut self) {
        self.writing = None;
        self.trouble = None;
        self.menu = None;
        self.only = None;
    }

    fn writes(&self, about: &About) -> Option<&Writing> {
        self.writing.as_ref().filter(|open| open.about == *about)
    }

    fn trouble_with(&self, about: &About) -> Option<&String> {
        let (of, why) = self.trouble.as_ref()?;
        (of == about).then_some(why)
    }
}

impl BotsPage {
    pub(super) fn read_memory(&mut self, cx: &mut Context<BotsPage>) {
        if !self.is_open {
            return;
        }
        let reading = self
            .connection
            .update(cx, |connection, cx| connection.bot_memory(None, cx));
        self.memory.reading_all = Some(cx.spawn(async move |page, cx| {
            let read = reading.await;
            page.update(cx, |page, cx| {
                if let Some(read) = page.memory_or_why(read) {
                    page.memory.of_all = read;
                }
                cx.notify();
            })
            .ok();
        }));
        let selected = self.selected.clone();
        let Some(bot) = selected.filter(|_| self.tab == BotTab::Memory) else {
            return;
        };
        let reading = self.connection.update(cx, |connection, cx| {
            connection.bot_memory(Some(bot.clone()), cx)
        });
        self.memory.reading_one = Some(cx.spawn(async move |page, cx| {
            let read = reading.await;
            page.update(cx, |page, cx| {
                if let Some(read) = page.memory_or_why(read) {
                    page.memory.of_one = Some((bot, read));
                }
                cx.notify();
            })
            .ok();
        }));
    }

    fn memory_or_why(&mut self, read: Result<BotMemory, CallError>) -> Option<BotMemory> {
        match read {
            Ok(memory) => {
                self.memory.cant_read = None;
                return Some(memory);
            }
            Err(CallError::Closed) => {}
            Err(error) => self.memory.cant_read = Some(cant_do("read the memory", &error)),
        }
        None
    }

    fn write(
        &mut self,
        about: About,
        (description, text): (String, String),
        window: &mut Window,
        cx: &mut Context<BotsPage>,
    ) {
        let description = cx.new(|cx| InputState::new(window, cx).default_value(description));
        let text = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(FEWEST_LINES, MOST_LINES)
                .default_value(text)
        });
        text.update(cx, |text, cx| text.focus(window, cx));
        self.memory.trouble = None;
        self.memory.writing = Some(Writing {
            about,
            description,
            text,
        });
        cx.notify();
    }

    #[cfg(test)]
    pub(super) fn write_about_the_first(
        &mut self,
        window: &mut Window,
        cx: &mut Context<BotsPage>,
    ) {
        let first = self.memory.of_all.waiting.first();
        let first = first.expect("no fact waits").clone();
        let about = About::Waiting(first.bot, first.name);
        self.write(about, (first.description, first.text), window, cx);
    }

    #[cfg(test)]
    pub(super) fn open_the_third_fact(&mut self, window: &mut Window, cx: &mut Context<BotsPage>) {
        let (bot, memory) = self.memory.of_one.clone().expect("no memory is open");
        let third = memory.facts.get(2).expect("it knows too little").clone();
        let about = About::Known(bot, third.name);
        self.write(about, (third.description, third.text), window, cx);
    }

    fn stop_writing(&mut self, cx: &mut Context<BotsPage>) {
        self.memory.writing = None;
        self.memory.trouble = None;
        cx.notify();
    }

    fn what_you_wrote(&self, about: &About, cx: &Context<BotsPage>) -> Option<(String, String)> {
        let writing = self.memory.writes(about)?;
        let description = writing.description.read(cx).value().trim().to_string();
        let text = writing.text.read(cx).value().trim().to_string();
        Some((description, text))
    }

    fn keep(&mut self, fact: &WaitingFact, cx: &mut Context<BotsPage>) {
        let about = About::Waiting(fact.bot.clone(), fact.name.clone());
        let (description, text) = self.what_you_wrote(&about, cx).unzip();
        let params = KeepFactParams {
            bot: fact.bot.clone(),
            fact: fact.name.clone(),
            description,
            text,
        };
        let keeping = self
            .connection
            .update(cx, |connection, cx| connection.keep_bot_fact(params, cx));
        self.change_memory(about, "keep it", keeping, cx);
    }

    fn drop_it(&mut self, fact: &WaitingFact, cx: &mut Context<BotsPage>) {
        let params = DropFactParams {
            bot: fact.bot.clone(),
            fact: fact.name.clone(),
        };
        let about = About::Waiting(fact.bot.clone(), fact.name.clone());
        let dropping = self
            .connection
            .update(cx, |connection, cx| connection.drop_bot_fact(params, cx));
        self.change_memory(about, "drop it", dropping, cx);
    }

    fn save_fact(&mut self, bot: BotId, fact: &KnownFact, cx: &mut Context<BotsPage>) {
        let about = About::Known(bot.clone(), fact.name.clone());
        let Some((_, text)) = self.what_you_wrote(&about, cx) else {
            return;
        };
        let params = ChangeFactParams {
            bot,
            fact: fact.name.clone(),
            description: fact.description.clone(),
            text,
        };
        let saving = self
            .connection
            .update(cx, |connection, cx| connection.change_bot_fact(params, cx));
        self.change_memory(about, "save it", saving, cx);
    }

    fn forget(&mut self, bot: BotId, fact: &KnownFact, cx: &mut Context<BotsPage>) {
        let about = About::Known(bot.clone(), fact.name.clone());
        let params = ForgetFactParams {
            bot,
            fact: fact.name.clone(),
        };
        let forgetting = self
            .connection
            .update(cx, |connection, cx| connection.forget_bot_fact(params, cx));
        self.change_memory(about, "forget it", forgetting, cx);
    }

    fn undo(&mut self, bot: BotId, change: String, cx: &mut Context<BotsPage>) {
        let about = About::Change(bot.clone(), change.clone());
        let params = UndoMemoryParams { bot, change };
        let undoing = self
            .connection
            .update(cx, |connection, cx| connection.undo_bot_memory(params, cx));
        self.change_memory(about, "undo it", undoing, cx);
    }

    fn change_memory<T: 'static>(
        &mut self,
        about: About,
        what: &'static str,
        changing: Task<Result<T, CallError>>,
        cx: &mut Context<BotsPage>,
    ) {
        self.memory.trouble = None;
        cx.spawn(async move |page, cx| {
            let changed = changing.await;
            page.update(cx, |page, cx| {
                match changed {
                    Err(error) => page.memory.trouble = Some((about, cant_do(what, &error))),
                    Ok(_) if page.memory.writes(&about).is_some() => page.memory.writing = None,
                    Ok(_) => {}
                }
                page.read_memory(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }
}
