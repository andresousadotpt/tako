mod ask;
mod delete;
mod form;
mod groups;
pub mod labels;
mod menu;
mod new;
mod opened;
mod row;
mod runs;
mod view;

use std::rc::Rc;
use std::time::Duration;

use gpui::{App, Context, Entity, EventEmitter, Subscription, Task};
use jiff::ZonedDateTime;
use tako_protocol::CallError;
use tako_protocol::ask::ErrorSource;
use tako_protocol::notifier::NotificationButton;
use tako_protocol::schedule::{
    RunId, Schedule, ScheduleId, ScheduleList, ScheduleRunParams, ScheduleSetOnParams,
};
use tako_protocol::storage::RepoId;
use tako_protocol::types::Empty;

use self::delete::Deleting;
use self::menu::RowMenu;
use self::new::NewSchedule;
use self::opened::Opened;
use crate::arms_page::not_trusted::ReviewTheRepo;
use crate::connection::{Connection, ConnectionEvent};
use crate::link_state::LinkState;
use crate::parts::repo_badge::name_of_repo;
use crate::session_view::AskAnAgent;

const ONE_SECOND: Duration = Duration::from_secs(1);

type Clock = Rc<dyn Fn() -> ZonedDateTime>;

pub struct SchedulesPage {
    connection: Entity<Connection>,
    clock: Clock,
    list: Option<ScheduleList>,
    asked: Option<u64>,
    cant_list: Option<String>,
    opened: Option<Opened>,
    trouble: Option<(ScheduleId, String)>,
    ask_error: Option<(ErrorSource, String)>,
    menu: Option<RowMenu>,
    form: Option<NewSchedule>,
    deleting: Option<Deleting>,
    is_open: bool,
    reading: Task<()>,
    reading_runs: Task<()>,
    reading_log: Task<()>,
    ticking: Task<()>,
    _subscriptions: [Subscription; 2],
}

impl EventEmitter<AskAnAgent> for SchedulesPage {}
impl EventEmitter<ReviewTheRepo> for SchedulesPage {}

impl SchedulesPage {
    pub fn new(connection: Entity<Connection>, cx: &mut Context<SchedulesPage>) -> SchedulesPage {
        let subscriptions = [
            cx.observe(&connection, |page, _, cx| {
                page.read_once_connected(cx);
                cx.notify();
            }),
            cx.subscribe(&connection, |page, _, event, cx| match event {
                ConnectionEvent::SchedulesChanged => page.read(cx),
                ConnectionEvent::ScheduleOutput(run) => page.heard(run, cx),
                _ => {}
            }),
        ];
        SchedulesPage {
            connection,
            clock: Rc::new(ZonedDateTime::now),
            list: None,
            asked: None,
            cant_list: None,
            opened: None,
            trouble: None,
            ask_error: None,
            menu: None,
            form: None,
            deleting: None,
            is_open: false,
            reading: Task::ready(()),
            reading_runs: Task::ready(()),
            reading_log: Task::ready(()),
            ticking: Task::ready(()),
            _subscriptions: subscriptions,
        }
    }

    pub fn open(&mut self, cx: &mut Context<SchedulesPage>) {
        if self.is_open {
            return;
        }
        self.is_open = true;
        self.connection
            .update(cx, |connection, cx| connection.list_repos(cx));
        if self.is_connected(cx) {
            self.read(cx);
        }
        cx.notify();
    }

    pub fn show(
        &mut self,
        schedule: ScheduleId,
        button: Option<NotificationButton>,
        cx: &mut Context<SchedulesPage>,
    ) {
        self.close_the_row(cx);
        let mut opened = Opened::new(schedule, Vec::new());
        opened.button = button;
        self.opened = Some(opened);
        if self.is_connected(cx) {
            self.read(cx);
        }
        cx.notify();
    }

    pub fn close(&mut self, cx: &mut Context<SchedulesPage>) {
        self.is_open = false;
        self.close_the_row(cx);
        self.menu = None;
        self.form = None;
        self.deleting = None;
        self.trouble = None;
        self.ask_error = None;
    }

    pub fn failed(&self) -> usize {
        let schedules = self.list.iter().flat_map(|list| &list.schedules);
        schedules
            .filter(|schedule| schedule.has_a_new_failure())
            .count()
    }

    pub fn set_ask_error(
        &mut self,
        error: Option<(ErrorSource, String)>,
        cx: &mut Context<SchedulesPage>,
    ) {
        self.ask_error = error;
        cx.notify();
    }

    fn now(&self) -> ZonedDateTime {
        (self.clock)()
    }

    fn is_connected(&self, cx: &App) -> bool {
        self.connection.read(cx).state() == LinkState::Connected
    }

    fn read_once_connected(&mut self, cx: &mut Context<SchedulesPage>) {
        let generation = self.connection.read(cx).generation();
        if self.is_connected(cx) && self.asked != Some(generation) {
            self.asked = Some(generation);
            self.read(cx);
        }
    }

    fn read(&mut self, cx: &mut Context<SchedulesPage>) {
        let listing = self
            .connection
            .update(cx, |connection, cx| connection.list_schedules(cx));
        self.reading = cx.spawn(async move |page, cx| {
            let listed = listing.await;
            page.update(cx, |page, cx| page.listed(listed, cx)).ok();
        });
    }

    fn listed(&mut self, listed: Result<ScheduleList, CallError>, cx: &mut Context<SchedulesPage>) {
        match listed {
            Ok(list) => {
                self.list = Some(list);
                self.cant_list = None;
                self.refresh_the_open_row(cx);
            }
            Err(CallError::Closed) => {}
            Err(error) => self.cant_list = Some(error.to_string()),
        }
        cx.notify();
    }

    fn schedule(&self, id: &ScheduleId) -> Option<&Schedule> {
        let mut schedules = self.list.as_ref()?.schedules.iter();
        schedules.find(|schedule| schedule.id == *id)
    }

    fn name_of(&self, repo: &RepoId, cx: &App) -> String {
        name_of_repo(repo, cx)
    }

    fn run_now(&mut self, schedule: ScheduleId, cx: &mut Context<SchedulesPage>) {
        self.open_the_row(schedule.clone(), cx);
        self.trouble = None;
        let starting = self.connection.update(cx, |connection, cx| {
            connection.run_schedule_now(schedule.clone(), cx)
        });
        cx.spawn(async move |page, cx| {
            let started = starting.await;
            page.update(cx, |page, cx| {
                match started {
                    Ok(started) => page.show_the_run(&schedule, started.run),
                    Err(error) => page.cant(schedule, labels::cant_do("run it", &error)),
                }
                page.read(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn cant(&mut self, schedule: ScheduleId, why: String) {
        self.trouble = Some((schedule, why));
    }

    fn stop(&mut self, schedule: ScheduleId, cx: &mut Context<SchedulesPage>) {
        let stopping = self.connection.update(cx, |connection, cx| {
            connection.stop_schedule(schedule.clone(), cx)
        });
        self.say_if_it_fails(schedule, "stop it", stopping, cx);
    }

    fn turn(&mut self, schedule: ScheduleId, on: bool, cx: &mut Context<SchedulesPage>) {
        let params = ScheduleSetOnParams {
            schedule: schedule.clone(),
            on,
        };
        let turning = self
            .connection
            .update(cx, |connection, cx| connection.set_schedule_on(params, cx));
        let what = if on { "turn it on" } else { "turn it off" };
        self.say_if_it_fails(schedule, what, turning, cx);
    }

    fn say_if_it_fails(
        &mut self,
        schedule: ScheduleId,
        what: &'static str,
        doing: Task<Result<Empty, CallError>>,
        cx: &mut Context<SchedulesPage>,
    ) {
        self.trouble = None;
        cx.spawn(async move |page, cx| {
            let done = doing.await;
            page.update(cx, |page, cx| {
                if let Err(error) = done {
                    page.cant(schedule, labels::cant_do(what, &error));
                }
                page.read(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn tick_while_it_runs(&mut self, cx: &mut Context<SchedulesPage>) {
        self.ticking = cx.spawn(async move |page, cx| {
            loop {
                cx.background_executor().timer(ONE_SECOND).await;
                let goes_on = page.update(cx, |page, cx| {
                    cx.notify();
                    page.shows_a_working_run()
                });
                if !matches!(goes_on, Ok(true)) {
                    return;
                }
            }
        });
    }

    fn shows_a_working_run(&self) -> bool {
        let opened = self.opened.as_ref();
        opened
            .and_then(|opened| self.schedule(&opened.schedule))
            .is_some_and(Schedule::is_running)
    }

    #[cfg(test)]
    pub fn set_the_clock(&mut self, now: &str) {
        let now: ZonedDateTime = now.parse().expect("not a time");
        self.clock = Rc::new(move || now.clone());
    }

    #[cfg(test)]
    pub fn do_in_a_preview(
        &mut self,
        does: &str,
        window: &mut gpui::Window,
        cx: &mut Context<SchedulesPage>,
    ) {
        let schedules = self.list.iter().flat_map(|list| &list.schedules);
        let schedules: Vec<ScheduleId> = schedules.map(|schedule| schedule.id.clone()).collect();
        match does {
            "open the first" => self.open_the_row(schedules[0].clone(), cx),
            "open the second" => self.open_the_row(schedules[1].clone(), cx),
            "open the menu" => {
                self.open_the_row(schedules[0].clone(), cx);
                self.open_the_menu(schedules[0].clone(), window, cx);
            }
            "delete the first" => self.ask_to_delete(schedules[0].clone(), window, cx),
            "new schedule" => self.open_the_form(window, cx),
            "new weekly one" => self.fill_the_form_for_a_preview("every week", window, cx),
            "new one with a wrong cron line" => {
                self.fill_the_form_for_a_preview("cron", window, cx);
            }
            _ => panic!("the Schedules page can't do {does}"),
        }
    }
}

fn run_of(schedule: &ScheduleId, run: &RunId) -> ScheduleRunParams {
    ScheduleRunParams {
        schedule: schedule.clone(),
        run: run.clone(),
    }
}
