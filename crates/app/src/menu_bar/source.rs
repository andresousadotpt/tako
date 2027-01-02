use std::collections::BTreeSet;
use std::path::Path;
use std::time::Duration;

use gpui::{App, Context, Entity, EventEmitter, Subscription, Task};
use tako_protocol::agent::shown_name;
use tako_protocol::bot::Bot;
use tako_protocol::practice::{PracticeItem, PracticeQuickItemParams};
use tako_protocol::schedule::Schedule;
use tako_protocol::types::{SessionId, SessionState, SessionSummary, WaitsFor};

use super::model::{Asked, MenuModel, Seen, SeenSession};
use super::setting;
use crate::connection::{Connection, ConnectionEvent};
use crate::flash_round::at_work::who_works;
use crate::labels::{self, menu_bar::what_waits};
use crate::link_state::LinkState;
use crate::{session_status, sessions, shortcut};

const AT_MOST_ONCE_IN: Duration = Duration::from_secs(1);

pub struct MenuChanged;

#[derive(Default)]
struct PracticeLine {
    item: Option<PracticeItem>,
    was_asked_for: bool,
    asking: Option<Task<()>>,
}

pub struct MenuBar {
    connection: Entity<Connection>,
    generation: Option<u64>,
    bots: Vec<Bot>,
    schedules: Vec<Schedule>,
    loaded: BTreeSet<SessionId>,
    practice: PracticeLine,
    model: MenuModel,
    reading_bots: Option<Task<()>>,
    reading_schedules: Option<Task<()>>,
    resting: Option<Task<()>>,
    changed_while_resting: bool,
    _subscriptions: [Subscription; 2],
}

impl EventEmitter<MenuChanged> for MenuBar {}

impl MenuBar {
    pub fn new(connection: Entity<Connection>, cx: &mut Context<MenuBar>) -> MenuBar {
        let subscriptions = [
            cx.observe(&connection, |menu, _, cx| menu.something_changed(cx)),
            cx.subscribe(&connection, |menu, _, event, cx| menu.heard(event, cx)),
        ];
        let mut menu = MenuBar {
            connection,
            generation: None,
            bots: Vec::new(),
            schedules: Vec::new(),
            loaded: BTreeSet::new(),
            practice: PracticeLine::default(),
            model: MenuModel::default(),
            reading_bots: None,
            reading_schedules: None,
            resting: None,
            changed_while_resting: false,
            _subscriptions: subscriptions,
        };
        menu.something_changed(cx);
        menu
    }

    pub fn model(&self) -> &MenuModel {
        &self.model
    }

    pub fn practice_now(&self, cx: &App) -> Option<(SessionId, PracticeItem)> {
        let session = self.session_at_work(cx)?;
        Some((session, self.practice.item.clone()?))
    }

    fn heard(&mut self, event: &ConnectionEvent, cx: &mut Context<MenuBar>) {
        match event {
            ConnectionEvent::BotsChanged => self.read_the_bots(cx),
            ConnectionEvent::SchedulesChanged => self.read_the_schedules(cx),
            ConnectionEvent::PracticeChanged(_) => {
                self.practice.was_asked_for = false;
                self.something_changed(cx);
            }
            _ => {}
        }
    }

    fn something_changed(&mut self, cx: &mut Context<MenuBar>) {
        if self.resting.is_some() {
            self.changed_while_resting = true;
            return;
        }
        self.changed_while_resting = false;
        self.look(cx);
        self.resting = Some(cx.spawn(async move |menu, cx| {
            cx.background_executor().timer(AT_MOST_ONCE_IN).await;
            menu.update(cx, |menu, cx| {
                menu.resting = None;
                if menu.changed_while_resting {
                    menu.something_changed(cx);
                }
            })
            .ok();
        }));
    }

    fn look(&mut self, cx: &mut Context<MenuBar>) {
        if self.is_connected(cx) {
            self.start_over_with_a_new_takod(cx);
            self.load_the_open_sessions(cx);
            self.follow_the_arms(cx);
        }
        let model = self.seen(cx).menu();
        if model != self.model {
            self.model = model;
            cx.emit(MenuChanged);
        }
    }

    fn is_connected(&self, cx: &App) -> bool {
        self.connection.read(cx).state() == LinkState::Connected
    }

    fn start_over_with_a_new_takod(&mut self, cx: &mut Context<MenuBar>) {
        let generation = self.connection.read(cx).generation();
        if self.generation == Some(generation) {
            return;
        }
        self.generation = Some(generation);
        self.loaded.clear();
        self.practice = PracticeLine::default();
        self.read_the_bots(cx);
        self.read_the_schedules(cx);
    }

    fn read_the_bots(&mut self, cx: &mut Context<MenuBar>) {
        let connection = &self.connection;
        let listing = connection.update(cx, |connection, cx| connection.list_bots(cx));
        self.reading_bots = Some(cx.spawn(async move |menu, cx| {
            let listed = listing.await;
            menu.update(cx, |menu, cx| match listed {
                Ok(listed) => {
                    menu.bots = listed.bots;
                    menu.something_changed(cx);
                }
                Err(error) => tracing::warn!(%error, "the menu can't list your bots"),
            })
            .ok();
        }));
    }

    fn read_the_schedules(&mut self, cx: &mut Context<MenuBar>) {
        let connection = &self.connection;
        let listing = connection.update(cx, |connection, cx| connection.list_schedules(cx));
        self.reading_schedules = Some(cx.spawn(async move |menu, cx| {
            let listed = listing.await;
            menu.update(cx, |menu, cx| match listed {
                Ok(listed) => {
                    menu.schedules = listed.schedules;
                    menu.something_changed(cx);
                }
                Err(error) => tracing::warn!(%error, "the menu can't list your schedules"),
            })
            .ok();
        }));
    }

    fn load_the_open_sessions(&mut self, cx: &mut Context<MenuBar>) {
        let connection = self.connection.read(cx);
        let live = connection.live_sessions();
        let open = connection.sessions().iter().filter(|summary| {
            summary.state != SessionState::Done && live.session(&summary.session).is_none()
        });
        let unknown: Vec<SessionId> = open.map(|summary| summary.session.clone()).collect();
        for session in unknown {
            if self.loaded.insert(session.clone()) {
                self.connection
                    .update(cx, |connection, cx| connection.load_session(session, cx))
                    .detach();
            }
        }
    }

    fn follow_the_arms(&mut self, cx: &mut Context<MenuBar>) {
        let is_time = setting::is_on(self.connection.read(cx).setting(&setting::key()))
            && self.session_at_work(cx).is_some();
        if !is_time {
            self.practice = PracticeLine::default();
        } else if !self.practice.was_asked_for {
            self.practice.was_asked_for = true;
            self.ask_for_a_practice_item(cx);
        }
    }

    fn ask_for_a_practice_item(&mut self, cx: &mut Context<MenuBar>) {
        let params = PracticeQuickItemParams { seen: Vec::new() };
        let asking = self.connection.update(cx, |connection, cx| {
            connection.quick_practice_item(params, cx)
        });
        self.practice.asking = Some(cx.spawn(async move |menu, cx| {
            let found = asking.await;
            menu.update(cx, |menu, cx| {
                menu.practice.item = found.map(|found| found.item).unwrap_or_else(|error| {
                    tracing::warn!(%error, "the menu can't get a practice item");
                    None
                });
                menu.something_changed(cx);
            })
            .ok();
        }));
    }

    fn session_at_work(&self, cx: &App) -> Option<SessionId> {
        let connection = self.connection.read(cx);
        let works = |summary: &&SessionSummary| {
            let live = connection.live_sessions().session(&summary.session);
            live.is_some_and(|live| who_works(live.info()).is_some())
        };
        let session = connection.sessions().iter().find(works)?;
        Some(session.session.clone())
    }

    fn seen(&self, cx: &App) -> Seen<'_> {
        let shortcut = shortcut::held(cx);
        if !self.is_connected(cx) {
            return Seen {
                shortcut,
                ..Seen::default()
            };
        }
        let connection = self.connection.read(cx);
        let question = self.practice.item.as_ref();
        Seen {
            is_connected: true,
            permissions: permissions(connection),
            sessions: seen_sessions(connection, cx),
            bots: &self.bots,
            schedules: &self.schedules,
            question: question.map(|item| item.question.as_str()),
            shortcut,
        }
    }
}

fn permissions(connection: &Connection) -> Vec<Asked> {
    let live = connection.live_sessions();
    let sessions = connection.sessions().iter();
    sessions
        .flat_map(|summary| live.prompts(&summary.session))
        .map(|asked| {
            let session = live.session(&asked.session);
            let arm = session.and_then(|session| session.arm_info(&asked.arm));
            let agent = arm.map_or("", |arm| arm.agent.as_str());
            let agent = shown_name(connection.agents(), agent);
            let worktree = arm.and_then(|arm| arm.work_folder());
            let worktree = worktree.unwrap_or(Path::new(""));
            let question = labels::prompt_question(&asked.arm, agent, &asked.tool_call, worktree);
            let subject = question.subject.unwrap_or_default();
            Asked {
                session: asked.session.clone(),
                what: format!("{} {subject}", question.title),
            }
        })
        .collect()
}

fn seen_sessions(connection: &Connection, cx: &App) -> Vec<SeenSession> {
    let mut lines = session_status::lines(connection, cx);
    let sessions = connection.sessions().iter();
    sessions
        .filter(|summary| summary.waits_for != Some(WaitsFor::Permission))
        .map(|summary| SeenSession {
            session: summary.session.clone(),
            title: sessions::title(summary),
            state: summary.state,
            says: match summary.waits_for {
                Some(waits_for) => {
                    let live = connection.live_sessions().session(&summary.session);
                    let task = live.and_then(|live| live.info().task.as_ref());
                    let run = task.and_then(|task| task.run.as_ref());
                    Some(what_waits(waits_for, run).to_string())
                }
                None => lines.remove(&summary.session).map(|line| line.text),
            },
        })
        .collect()
}
