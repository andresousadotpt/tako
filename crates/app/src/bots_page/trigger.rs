mod draw;
pub mod events;

use std::rc::Rc;

use gpui::{
    App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, SharedString,
    Subscription, Window,
};
use gpui_component::input::{InputEvent, InputState};
use jiff::ZonedDateTime;
use tako_protocol::bot::BotTrigger;
use tako_protocol::bot::setup::NewTrigger;

use self::events::{EVENTS, SHOWN_FIRST};
use crate::connection::Connection;
use crate::set_times::{SetTimes, TimesChanged};
use crate::settings_page::menu::{ChoiceMenu, MenuEvent, MenuKind};

const EVERY_WIDTH: f32 = 120.;
const EACH_MINUTE: &str = "1m";
const EVERY: [&str; 7] = [EACH_MINUTE, "5m", "15m", "30m", "1h", "6h", "1d"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartsWith {
    YourChat,
    SetTimes,
    AChange,
    GitHub,
}

impl StartsWith {
    const ALL: [StartsWith; 4] = [
        StartsWith::YourChat,
        StartsWith::SetTimes,
        StartsWith::AChange,
        StartsWith::GitHub,
    ];

    const fn label(self) -> &'static str {
        match self {
            StartsWith::YourChat => "You chat",
            StartsWith::SetTimes => "Set times",
            StartsWith::AChange => "A change",
            StartsWith::GitHub => "GitHub",
        }
    }

    const fn id(self) -> &'static str {
        match self {
            StartsWith::YourChat => "starts-with-your-chat",
            StartsWith::SetTimes => "starts-at-set-times",
            StartsWith::AChange => "starts-with-a-change",
            StartsWith::GitHub => "starts-from-github",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Watches {
    YourPullRequests,
    ACommand,
}

struct EveryMenu {
    menu: Entity<ChoiceMenu>,
    _events: Subscription,
}

pub struct TriggerChanged;

pub struct TriggerForm {
    starts_with: StartsWith,
    times: Entity<SetTimes>,
    watches: Watches,
    command: Entity<InputState>,
    prs_every: String,
    command_every: String,
    every_menu: Option<EveryMenu>,
    events: Vec<String>,
    shows_more_events: bool,
    dialog: FocusHandle,
    _changes: [Subscription; 2],
}

impl EventEmitter<TriggerChanged> for TriggerForm {}

fn written(every_ms: u64) -> String {
    let seconds = every_ms / 1000;
    for (unit, letter) in [(24 * 3600, 'd'), (3600, 'h'), (60, 'm')] {
        if seconds > 0 && seconds.is_multiple_of(unit) {
            return format!("{}{letter}", seconds / unit);
        }
    }
    format!("{seconds}s")
}

fn said(every: &str) -> String {
    let (number, unit) = every.split_at(every.len().saturating_sub(1));
    match (number, unit) {
        ("1", "d") => "1 day".to_string(),
        (number, "d") => format!("{number} days"),
        (number, "h") => format!("{number} h"),
        (number, "m") => format!("{number} min"),
        (number, _) => format!("{number} s"),
    }
}

impl TriggerForm {
    pub fn new(
        connection: Entity<Connection>,
        clock: Rc<dyn Fn() -> ZonedDateTime>,
        dialog: FocusHandle,
        window: &mut Window,
        cx: &mut Context<TriggerForm>,
    ) -> TriggerForm {
        let times = cx.new(|cx| SetTimes::new(connection, clock, dialog.clone(), window, cx));
        let command = cx.new(|cx| InputState::new(window, cx).placeholder("./status.sh"));
        let changes = [
            cx.subscribe(&times, |form, _, _: &TimesChanged, cx| form.changed(cx)),
            cx.subscribe(&command, |form, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    form.changed(cx);
                }
            }),
        ];
        TriggerForm {
            starts_with: StartsWith::YourChat,
            times,
            watches: Watches::YourPullRequests,
            command,
            prs_every: EACH_MINUTE.to_string(),
            command_every: "5m".to_string(),
            every_menu: None,
            events: EVENTS[..2].iter().map(|one| one.name.to_string()).collect(),
            shows_more_events: false,
            dialog,
            _changes: changes,
        }
    }

    pub fn show(&mut self, trigger: &BotTrigger, window: &mut Window, cx: &mut Context<Self>) {
        match trigger {
            BotTrigger::You => self.starts_with = StartsWith::YourChat,
            BotTrigger::Cron { cron, .. } => self.show_times(cron, window, cx),
            BotTrigger::YourPullRequests { every_ms } => {
                self.starts_with = StartsWith::AChange;
                self.watches = Watches::YourPullRequests;
                self.prs_every = written(*every_ms);
            }
            BotTrigger::Command { run, every_ms } => {
                self.starts_with = StartsWith::AChange;
                self.watches = Watches::ACommand;
                self.command_every = written(*every_ms);
                self.command
                    .update(cx, |command, cx| command.set_value(run.clone(), window, cx));
            }
            BotTrigger::Webhook { events } => {
                self.starts_with = StartsWith::GitHub;
                self.events.clone_from(events);
                let shown = EVENTS[..SHOWN_FIRST].iter();
                let shown: Vec<&str> = shown.map(|one| one.name).collect();
                self.shows_more_events = events.iter().any(|one| !shown.contains(&one.as_str()));
            }
        }
        self.changed(cx);
    }

    pub fn show_times(&mut self, cron: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.starts_with = StartsWith::SetTimes;
        self.times
            .update(cx, |times, cx| times.show(cron, window, cx));
        self.changed(cx);
    }

    pub fn picked(&self, cx: &App) -> Option<NewTrigger> {
        Some(match (self.starts_with, self.watches) {
            (StartsWith::YourChat, _) => NewTrigger::You,
            (StartsWith::SetTimes, _) => NewTrigger::Cron {
                cron: self.times.read(cx).line(cx)?,
            },
            (StartsWith::AChange, Watches::YourPullRequests) => NewTrigger::YourPullRequests {
                every: self.prs_every.clone(),
            },
            (StartsWith::AChange, Watches::ACommand) => {
                let run = self.command.read(cx).value().trim().to_string();
                NewTrigger::Command {
                    run: Some(run).filter(|run| !run.is_empty())?,
                    every: self.command_every.clone(),
                }
            }
            (StartsWith::GitHub, _) => NewTrigger::Webhook {
                events: Some(self.events.clone()).filter(|events| !events.is_empty())?,
            },
        })
    }

    pub fn has_a_menu(&self, cx: &App) -> bool {
        self.every_menu.is_some() || self.times.read(cx).has_a_menu()
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        cx.emit(TriggerChanged);
        cx.notify();
    }

    fn start_with(&mut self, starts_with: StartsWith, cx: &mut Context<Self>) {
        self.starts_with = starts_with;
        self.changed(cx);
    }

    fn watch(&mut self, watches: Watches, cx: &mut Context<Self>) {
        self.watches = watches;
        self.changed(cx);
    }

    fn turn_event(&mut self, name: &str, cx: &mut Context<Self>) {
        match self.events.iter().position(|event| event == name) {
            Some(place) => {
                self.events.remove(place);
            }
            None => self.events.push(name.to_string()),
        }
        self.changed(cx);
    }

    fn show_more_events(&mut self, cx: &mut Context<Self>) {
        self.shows_more_events = true;
        cx.notify();
    }

    fn open_every(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut choices: Vec<String> = EVERY.map(str::to_string).into();
        if !choices.contains(&self.command_every) {
            choices.push(self.command_every.clone());
        }
        let on = choices.iter().position(|one| *one == self.command_every);
        let shown = choices.iter().map(|one| SharedString::from(said(one)));
        let shown = shown.collect();
        let menu = cx.new(|cx| {
            ChoiceMenu::new(shown, on, MenuKind::Plain, window, cx).with_width(EVERY_WIDTH)
        });
        menu.focus_handle(cx).focus(window, cx);
        let events = cx.subscribe_in(&menu, window, move |form, _, event, window, cx| {
            form.every_menu = None;
            form.dialog.focus(window, cx);
            if let MenuEvent::Picked(picked) = event {
                form.command_every.clone_from(&choices[*picked]);
            }
            form.changed(cx);
        });
        self.every_menu = Some(EveryMenu {
            menu,
            _events: events,
        });
        self.changed(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_between_looks_reads_as_it_was_written() {
        for every in EVERY {
            let (number, unit) = every.split_at(every.len() - 1);
            let seconds = match unit {
                "d" => 24 * 3600,
                "h" => 3600,
                _ => 60,
            };
            let number: u64 = number.parse().unwrap();
            assert_eq!(written(number * seconds * 1000), every);
        }
        assert_eq!(written(90_000), "90s");
        assert_eq!(said("90s"), "90 s");
        assert_eq!(said("5m"), "5 min");
        assert_eq!(said("1d"), "1 day");
    }
}
