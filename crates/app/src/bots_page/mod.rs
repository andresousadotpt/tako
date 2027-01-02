mod changes;
mod chat;
mod connect;
mod delete;
mod empty;
mod faces;
mod goal;
pub mod labels;
mod line;
mod list;
mod memory;
mod menu;
mod new;
mod runs;
#[cfg(test)]
pub mod samples;
mod settings;
mod tabs;
mod trigger;
mod trouble;
mod view;

use std::rc::Rc;
use std::time::Duration;

use gpui::{App, Context, Entity, EventEmitter, Subscription, Task, Window};
use jiff::ZonedDateTime;
use tako_protocol::CallError;
use tako_protocol::ask::ErrorSource;
use tako_protocol::bot::{Bot, BotId, BotList, BotRunState, SandboxCheck};
use tako_protocol::storage::RepoId;

use self::changes::Changes;
pub use self::changes::OpenABotsFile;
use self::chat::Chat;
use self::connect::Steps;
use self::delete::Deleting;
use self::faces::Faces;
use self::memory::Memory;
use self::menu::BotMenu;
use self::new::NewBot;
use self::runs::Runs;
use self::settings::Settings;
use self::tabs::BotTab;
use crate::arms_page::not_trusted::ReviewTheRepo;
use crate::connection::{Connection, ConnectionEvent};
use crate::link_state::LinkState;
use crate::parts::repo_badge::name_of_repo;
use crate::session_view::AskAnAgent;
use crate::settings_page::sections::Section;

const TICK: Duration = Duration::from_secs(10);

type Clock = Rc<dyn Fn() -> ZonedDateTime>;

pub struct OpenSettingsAt(pub Section);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InANarrowWindow {
    TheList,
    TheBot,
}

pub struct BotsPage {
    connection: Entity<Connection>,
    clock: Clock,
    list: Option<BotList>,
    asked: Option<u64>,
    cant_list: Option<String>,
    sandbox: Option<SandboxCheck>,
    selected: Option<BotId>,
    narrow: InANarrowWindow,
    trouble: Option<(BotId, String)>,
    ask_error: Option<(ErrorSource, String)>,
    menu: Option<BotMenu>,
    tab: BotTab,
    chat: Chat,
    changes: Option<Changes>,
    runs: Runs,
    memory: Memory,
    reviews_memory: bool,
    form: Option<NewBot>,
    steps: Option<Steps>,
    settings: Settings,
    faces: Option<Faces>,
    deleting: Option<Deleting>,
    is_open: bool,
    reading: Task<()>,
    checking_the_sandbox: Task<()>,
    ticking: Task<()>,
    _subscriptions: [Subscription; 2],
}

impl EventEmitter<AskAnAgent> for BotsPage {}
impl EventEmitter<ReviewTheRepo> for BotsPage {}
impl EventEmitter<OpenSettingsAt> for BotsPage {}
impl EventEmitter<OpenABotsFile> for BotsPage {}

impl BotsPage {
    pub fn new(
        connection: Entity<Connection>,
        window: &mut Window,
        cx: &mut Context<BotsPage>,
    ) -> BotsPage {
        let subscriptions = [
            cx.observe(&connection, |page, _, cx| {
                page.read_once_connected(cx);
                page.follow_the_run(cx);
                page.load_what_it_changed(cx);
                cx.notify();
            }),
            cx.subscribe(&connection, |page, _, event, cx| {
                if let ConnectionEvent::BotsChanged = event {
                    page.read(cx);
                }
            }),
        ];
        BotsPage {
            connection,
            clock: Rc::new(ZonedDateTime::now),
            list: None,
            asked: None,
            cant_list: None,
            sandbox: None,
            selected: None,
            narrow: InANarrowWindow::TheList,
            trouble: None,
            ask_error: None,
            menu: None,
            tab: BotTab::Chat,
            chat: Chat::new(window, cx),
            changes: None,
            runs: Runs::default(),
            memory: Memory::default(),
            reviews_memory: false,
            form: None,
            steps: None,
            settings: Settings::default(),
            faces: None,
            deleting: None,
            is_open: false,
            reading: Task::ready(()),
            checking_the_sandbox: Task::ready(()),
            ticking: Task::ready(()),
            _subscriptions: subscriptions,
        }
    }

    pub fn open(&mut self, cx: &mut Context<BotsPage>) {
        if self.is_open {
            return;
        }
        self.is_open = true;
        self.connection
            .update(cx, |connection, cx| connection.list_repos(cx));
        if self.is_connected(cx) {
            self.read(cx);
            self.check_the_sandbox(cx);
        }
        self.follow_the_run(cx);
        cx.notify();
    }

    pub fn show(&mut self, bot: BotId, cx: &mut Context<BotsPage>) {
        self.reviews_memory = false;
        self.select(bot, cx);
        if self.is_connected(cx) {
            self.read(cx);
        }
    }

    pub fn close(&mut self, cx: &mut Context<BotsPage>) {
        self.is_open = false;
        self.close_the_changes(cx);
        self.narrow = InANarrowWindow::TheList;
        self.trouble = None;
        self.ask_error = None;
        self.menu = None;
        self.reviews_memory = false;
        self.form = None;
        self.steps = None;
        self.faces = None;
        self.deleting = None;
        self.settings.close();
        self.memory.close();
        self.ticking = Task::ready(());
    }

    pub fn stuck(&self) -> usize {
        let bots = self.list.iter().flat_map(|list| &list.bots);
        bots.filter(|bot| is_in(bot, BotRunState::Stuck)).count()
    }

    pub fn set_ask_error(
        &mut self,
        error: Option<(ErrorSource, String)>,
        cx: &mut Context<BotsPage>,
    ) {
        if let Some(changes) = &self.changes {
            changes
                .story()
                .clone()
                .update(cx, |story, cx| story.set_ask_error(error.as_ref(), cx));
        }
        self.ask_error = error;
        cx.notify();
    }

    fn now(&self) -> ZonedDateTime {
        (self.clock)()
    }

    fn is_connected(&self, cx: &App) -> bool {
        self.connection.read(cx).state() == LinkState::Connected
    }

    fn read_once_connected(&mut self, cx: &mut Context<BotsPage>) {
        let generation = self.connection.read(cx).generation();
        if self.is_connected(cx) && self.asked != Some(generation) {
            self.asked = Some(generation);
            self.read(cx);
            if self.is_open {
                self.check_the_sandbox(cx);
            }
        }
    }

    fn read(&mut self, cx: &mut Context<BotsPage>) {
        let listing = self
            .connection
            .update(cx, |connection, cx| connection.list_bots(cx));
        self.reading = cx.spawn(async move |page, cx| {
            let listed = listing.await;
            page.update(cx, |page, cx| page.listed(listed, cx)).ok();
        });
    }

    fn check_the_sandbox(&mut self, cx: &mut Context<BotsPage>) {
        let checking = self
            .connection
            .update(cx, |connection, cx| connection.check_sandbox(cx));
        self.checking_the_sandbox = cx.spawn(async move |page, cx| {
            if let Ok(checked) = checking.await {
                page.update(cx, |page, cx| {
                    page.sandbox = Some(checked);
                    cx.notify();
                })
                .ok();
            }
        });
    }

    fn listed(&mut self, listed: Result<BotList, CallError>, cx: &mut Context<BotsPage>) {
        match listed {
            Ok(list) => {
                self.list = Some(list);
                self.cant_list = None;
                self.keep_one_selected(cx);
                self.follow_the_run(cx);
                self.read_the_runs(cx);
                self.read_memory(cx);
                self.read_for_settings(cx);
                self.save_the_new_secret(cx);
                self.tick_while_one_works(cx);
            }
            Err(CallError::Closed) => {}
            Err(error) => self.cant_list = Some(error.to_string()),
        }
        cx.notify();
    }

    fn keep_one_selected(&mut self, cx: &mut Context<BotsPage>) {
        let Some(list) = &self.list else {
            return;
        };
        let selected = self.selected.as_ref();
        if selected.is_some_and(|id| list.bots.iter().any(|bot| bot.id == *id)) {
            return;
        }
        let groups = list::groups(list);
        let first = groups.first().and_then(|group| group.bots.first());
        self.selected = first.map(|bot| bot.id.clone());
        self.tab = BotTab::Chat;
        self.chat.older = None;
        self.narrow = InANarrowWindow::TheList;
        self.close_the_changes(cx);
    }

    fn select(&mut self, bot: BotId, cx: &mut Context<BotsPage>) {
        self.trouble = None;
        self.menu = None;
        self.selected = Some(bot);
        self.narrow = InANarrowWindow::TheBot;
        self.tab = BotTab::Chat;
        self.chat.older = None;
        self.faces = None;
        self.settings.close();
        self.memory.close();
        self.close_the_changes(cx);
        self.follow_the_run(cx);
        cx.notify();
    }

    fn back_to_the_list(&mut self, cx: &mut Context<BotsPage>) {
        self.narrow = InANarrowWindow::TheList;
        cx.notify();
    }

    fn selected_bot(&self) -> Option<&Bot> {
        let selected = self.selected.as_ref()?;
        let mut bots = self.list.as_ref()?.bots.iter();
        bots.find(|bot| bot.id == *selected)
    }

    fn name_of(&self, repo: &RepoId, cx: &App) -> String {
        name_of_repo(repo, cx)
    }

    fn start(&mut self, bot: BotId, cx: &mut Context<BotsPage>) {
        let starting = self
            .connection
            .update(cx, |connection, cx| connection.run_bot(bot.clone(), cx));
        self.say_if_it_fails(bot, "start it", starting, cx);
    }

    fn stop(&mut self, bot: BotId, cx: &mut Context<BotsPage>) {
        let stopping = self
            .connection
            .update(cx, |connection, cx| connection.stop_bot(bot.clone(), cx));
        self.say_if_it_fails(bot, "stop it", stopping, cx);
    }

    fn turn(&mut self, bot: BotId, on: bool, cx: &mut Context<BotsPage>) {
        let turning = self.connection.update(cx, |connection, cx| {
            connection.set_bot_on(bot.clone(), on, cx)
        });
        let what = if on { "turn it on" } else { "turn it off" };
        self.say_if_it_fails(bot, what, turning, cx);
    }

    fn say_if_it_fails<T: 'static>(
        &mut self,
        bot: BotId,
        what: &'static str,
        doing: Task<Result<T, CallError>>,
        cx: &mut Context<BotsPage>,
    ) {
        self.trouble = None;
        cx.spawn(async move |page, cx| {
            let done = doing.await;
            page.update(cx, |page, cx| {
                if let Err(error) = done {
                    page.trouble = Some((bot, labels::cant_do(what, &error)));
                }
                page.read(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn tick_while_one_works(&mut self, cx: &mut Context<BotsPage>) {
        self.ticking = cx.spawn(async move |page, cx| {
            loop {
                cx.background_executor().timer(TICK).await;
                let goes_on = page.update(cx, |page, cx| {
                    cx.notify();
                    page.is_open && page.one_works()
                });
                if !matches!(goes_on, Ok(true)) {
                    return;
                }
            }
        });
    }

    fn one_works(&self) -> bool {
        let mut bots = self.list.iter().flat_map(|list| &list.bots);
        bots.any(|bot| is_in(bot, BotRunState::Working))
    }

    #[cfg(test)]
    pub fn set_the_clock(&mut self, now: &str) {
        let now: ZonedDateTime = now.parse().expect("not a time");
        self.clock = Rc::new(move || now.clone());
    }

    #[cfg(test)]
    pub fn do_in_a_preview(&mut self, does: &str, window: &mut Window, cx: &mut Context<BotsPage>) {
        match does.strip_prefix("select ") {
            Some(name) => {
                let mut bots = self.list.iter().flat_map(|list| &list.bots);
                let bot = bots.find(|bot| bot.id.name == name);
                let id = bot.expect("no such bot").id.clone();
                self.select(id, cx);
            }
            None => match does {
                "allow the first" => {
                    let refusals = self.shown_run().map(|run| &run.refusals);
                    let first = refusals.and_then(|all| all.first());
                    let what = first.expect("tako blocked nothing").what.clone();
                    self.chat.allow(what);
                    cx.notify();
                }
                "open the menu" => self.open_menu(menu::WhichMenu::More, window, cx),
                "show the runs" => self.show_tab(BotTab::Runs, cx),
                "open the inbox idea" => self.open_the_form(Some(&empty::IDEAS[1]), window, cx),
                "show the steps" => {
                    let bot = self.selected.clone().expect("no bot is open");
                    self.show_the_steps(bot, connect::Secret::New, window, cx);
                }
                _ if does.starts_with("fill in ") => {
                    let what = does.trim_start_matches("fill in ");
                    self.fill_the_form_for_a_preview(what, window, cx);
                }
                "show the settings" => self.show_tab(BotTab::Settings, cx),
                "edit the goal" => self.edit_the_goal(window, cx),
                "change what starts it" => self.change_what_starts_it(window, cx),
                "start it from GitHub" => self.start_it_from_github(window, cx),
                "show the changes" => {
                    let run = self.shown_run().expect("it has no run").clone();
                    self.show_the_changes(run, cx);
                }
                _ if does.starts_with("write the rule ") => {
                    let rule = does.trim_start_matches("write the rule ");
                    self.write_this_rule(rule, window, cx);
                }
                "open the faces" => self.open_the_faces(window, cx),
                "ask to delete it" => {
                    let bot = self.selected.clone().expect("no bot is open");
                    self.ask_to_delete(bot, window, cx);
                }
                "show the memory" => self.show_tab(BotTab::Memory, cx),
                "review the facts" => self.open_the_review(cx),
                "write your words" => self.write_about_the_first(window, cx),
                "open a fact" => self.open_the_third_fact(window, cx),
                "open an old run" => {
                    let oldest = self.runs.newest_first.last();
                    let oldest = oldest.expect("it has no runs").run.clone();
                    self.open_the_chat_of(&oldest, cx);
                }
                _ => panic!("the Bots page can't do {does}"),
            },
        }
    }
}

fn is_in(bot: &Bot, state: BotRunState) -> bool {
    bot.newest.as_ref().is_some_and(|run| run.state == state)
}
