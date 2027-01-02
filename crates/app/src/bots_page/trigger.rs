mod draw;
pub mod events;
mod show;

use std::rc::Rc;

use gpui::{
    App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, SharedString,
    Subscription, Window,
};
use gpui_component::input::{InputEvent, InputState};
use jiff::ZonedDateTime;
use tako_protocol::agent::PermissionMode;
use tako_protocol::bot::setup::NewTrigger;

use self::events::EVENTS;
use super::settings::mode::acts_without_you;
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
    mode: PermissionMode,
    dialog: FocusHandle,
    _changes: [Subscription; 2],
}

impl EventEmitter<TriggerChanged> for TriggerForm {}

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
            mode: PermissionMode::Ask,
            dialog,
            _changes: changes,
        }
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

    pub fn with_mode(self, mode: PermissionMode) -> TriggerForm {
        TriggerForm { mode, ..self }
    }

    pub fn is_ruled_out_by_its_mode(&self) -> bool {
        let reads_strangers = matches!(self.starts_with, StartsWith::AChange | StartsWith::GitHub);
        reads_strangers && acts_without_you(self.mode)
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
    fn a_time_between_looks_is_said_in_words() {
        assert_eq!(said("90s"), "90 s");
        assert_eq!(said("5m"), "5 min");
        assert_eq!(said("1d"), "1 day");
    }
}
