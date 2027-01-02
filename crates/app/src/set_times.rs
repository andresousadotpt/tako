mod draw;

use std::rc::Rc;

use gpui::{
    App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, SharedString,
    Subscription, Task, Window,
};
use gpui_component::input::{InputEvent, InputState};
use jiff::ZonedDateTime;
use jiff::civil::Time;
use tako_protocol::schedule::CronRead;

use crate::connection::Connection;
use crate::settings_page::menu::{ChoiceMenu, MenuEvent, MenuKind};

const DAYS_WIDTH: f32 = 140.;
const FIRST_TIME: &str = "09:00";
const A_TIME_LOOKS_LIKE: &str = "A time looks like 09:00.";
const EACH_HOUR: &str = "0 * * * *";
const DAYS: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum When {
    Hour,
    Day,
    Week,
    Cron,
}

impl When {
    const ALL: [When; 4] = [When::Hour, When::Day, When::Week, When::Cron];

    const fn label(self) -> &'static str {
        match self {
            When::Hour => "Every hour",
            When::Day => "Every day",
            When::Week => "Every week",
            When::Cron => "Cron",
        }
    }

    const fn id(self) -> &'static str {
        match self {
            When::Hour => "every-hour",
            When::Day => "every-day",
            When::Week => "every-week",
            When::Cron => "own-cron-line",
        }
    }
}

struct Days {
    menu: Entity<ChoiceMenu>,
    _events: Subscription,
}

type Clock = Rc<dyn Fn() -> ZonedDateTime>;

pub struct TimesChanged;

pub struct SetTimes {
    connection: Entity<Connection>,
    clock: Clock,
    when: When,
    weekday: usize,
    time: Entity<InputState>,
    cron: Entity<InputState>,
    read: Option<CronRead>,
    days: Option<Days>,
    dialog: FocusHandle,
    reading: Task<()>,
    _events: [Subscription; 2],
}

impl EventEmitter<TimesChanged> for SetTimes {}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Picked {
    when: When,
    weekday: usize,
    time: String,
}

fn cron_line(picked: &Picked, line: &str) -> Result<String, &'static str> {
    let day = match picked.when {
        When::Hour => return Ok(EACH_HOUR.to_string()),
        When::Cron => return Ok(line.to_string()),
        When::Day => "*".to_string(),
        When::Week => ((picked.weekday + 1) % DAYS.len()).to_string(),
    };
    let time = Time::strptime("%H:%M", &picked.time).map_err(|_| A_TIME_LOOKS_LIKE)?;
    Ok(format!("{} {} * * {day}", time.minute(), time.hour()))
}

fn picked_by(line: &str) -> Picked {
    let other = |when| Picked {
        when,
        weekday: 0,
        time: FIRST_TIME.to_string(),
    };
    if line == EACH_HOUR {
        return other(When::Hour);
    }
    let parts: Vec<&str> = line.split_whitespace().collect();
    let [minute, hour, "*", "*", day] = parts[..] else {
        return other(When::Cron);
    };
    let (Ok(minute), Ok(hour)) = (minute.parse(), hour.parse()) else {
        return other(When::Cron);
    };
    let Ok(time) = Time::new(hour, minute, 0, 0) else {
        return other(When::Cron);
    };
    let time = time.strftime("%H:%M").to_string();
    match day.parse::<usize>() {
        _ if day == "*" => Picked {
            time,
            ..other(When::Day)
        },
        Ok(day) if day <= DAYS.len() => Picked {
            when: When::Week,
            weekday: (day + DAYS.len() - 1) % DAYS.len(),
            time,
        },
        _ => other(When::Cron),
    }
}

impl SetTimes {
    pub fn new(
        connection: Entity<Connection>,
        clock: Clock,
        dialog: FocusHandle,
        window: &mut Window,
        cx: &mut Context<SetTimes>,
    ) -> SetTimes {
        let time = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(FIRST_TIME)
                .default_value(FIRST_TIME)
        });
        let cron = cx.new(|cx| InputState::new(window, cx));
        let events = [&time, &cron].map(|field| {
            cx.subscribe(field, |times, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    times.changed(cx);
                }
            })
        });
        let mut times = SetTimes {
            connection,
            clock,
            when: When::Week,
            weekday: 0,
            time,
            cron,
            read: None,
            days: None,
            dialog,
            reading: Task::ready(()),
            _events: events,
        };
        times.changed(cx);
        times
    }

    pub fn show(&mut self, line: &str, window: &mut Window, cx: &mut Context<SetTimes>) {
        let picked = picked_by(line);
        let own_line = if picked.when == When::Cron { line } else { "" };
        let own_line = own_line.to_string();
        self.when = picked.when;
        self.weekday = picked.weekday;
        self.time
            .update(cx, |time, cx| time.set_value(picked.time, window, cx));
        self.cron
            .update(cx, |cron, cx| cron.set_value(own_line, window, cx));
        self.changed(cx);
    }

    pub fn line(&self, cx: &App) -> Option<String> {
        let can_run = matches!(self.read, Some(CronRead::Runs { .. }));
        self.cron_line(cx).ok().filter(|_| can_run)
    }

    pub fn has_a_menu(&self) -> bool {
        self.days.is_some()
    }

    #[cfg(test)]
    pub fn write_a_cron_line(&self, window: &mut Window, cx: &mut Context<SetTimes>) {
        self.cron.update(cx, |cron, cx| cron.focus(window, cx));
    }

    fn cron_line(&self, cx: &App) -> Result<String, &'static str> {
        let typed = |field: &Entity<InputState>| field.read(cx).value().trim().to_string();
        let picked = Picked {
            when: self.when,
            weekday: self.weekday,
            time: typed(&self.time),
        };
        cron_line(&picked, &typed(&self.cron))
    }

    fn changed(&mut self, cx: &mut Context<SetTimes>) {
        match self.cron_line(cx) {
            Ok(line) if line.is_empty() => {
                self.reading = Task::ready(());
                self.read = None;
            }
            Ok(line) => self.read_the_cron_line(line, cx),
            Err(message) => {
                self.reading = Task::ready(());
                self.read = Some(CronRead::Wrong {
                    message: message.to_string(),
                });
            }
        }
        self.say_it_changed(cx);
    }

    fn say_it_changed(&self, cx: &mut Context<SetTimes>) {
        cx.emit(TimesChanged);
        cx.notify();
    }

    fn read_the_cron_line(&mut self, line: String, cx: &mut Context<SetTimes>) {
        let reading = self
            .connection
            .update(cx, |connection, cx| connection.read_cron(line, cx));
        self.reading = cx.spawn(async move |times, cx| {
            let read = reading.await;
            times
                .update(cx, |times, cx| {
                    times.read = Some(read.unwrap_or_else(|error| CronRead::Wrong {
                        message: error.to_string(),
                    }));
                    times.say_it_changed(cx);
                })
                .ok();
        });
    }

    fn pick(&mut self, when: When, cx: &mut Context<SetTimes>) {
        self.when = when;
        self.changed(cx);
    }

    fn open_the_days(&mut self, window: &mut Window, cx: &mut Context<SetTimes>) {
        let days = DAYS.map(SharedString::from).into();
        let picked = Some(self.weekday);
        let menu = cx.new(|cx| {
            ChoiceMenu::new(days, picked, MenuKind::Plain, window, cx).with_width(DAYS_WIDTH)
        });
        menu.focus_handle(cx).focus(window, cx);
        let events = cx.subscribe_in(&menu, window, |times, _, event, window, cx| {
            times.days = None;
            times.dialog.focus(window, cx);
            if let MenuEvent::Picked(day) = event {
                times.weekday = *day;
            }
            times.changed(cx);
        });
        self.days = Some(Days {
            menu,
            _events: events,
        });
        self.say_it_changed(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(when: When, weekday: usize, time: &str) -> Picked {
        Picked {
            when,
            weekday,
            time: time.to_string(),
        }
    }

    #[test]
    fn each_choice_writes_its_cron_line() {
        let line = |when, weekday, time| cron_line(&at(when, weekday, time), "5 4 * * *");
        assert_eq!(line(When::Hour, 0, "").unwrap(), "0 * * * *");
        assert_eq!(line(When::Day, 0, "03:05").unwrap(), "5 3 * * *");
        assert_eq!(line(When::Week, 0, "9:00").unwrap(), "0 9 * * 1");
        assert_eq!(line(When::Week, 6, "09:00").unwrap(), "0 9 * * 0");
        assert_eq!(line(When::Cron, 0, "").unwrap(), "5 4 * * *");
    }

    #[test]
    fn a_time_that_isnt_one_says_what_it_looks_like() {
        for wrong in ["", "9", "25:00", "09:00 now"] {
            let line = cron_line(&at(When::Day, 0, wrong), "");
            assert_eq!(line, Err("A time looks like 09:00."));
        }
    }

    #[test]
    fn a_cron_line_picks_its_choice_again() {
        for picked in [
            at(When::Hour, 0, "09:00"),
            at(When::Day, 0, "03:05"),
            at(When::Week, 0, "09:00"),
            at(When::Week, 6, "23:59"),
        ] {
            assert_eq!(picked_by(&cron_line(&picked, "").unwrap()), picked);
        }
        assert_eq!(picked_by("0 9 * * 7"), at(When::Week, 6, "09:00"));
        for own in [
            "*/5 * * * *",
            "0 9 1 * *",
            "0 9 * * 1-5",
            "0 99 * * 1",
            "0 9 * * 8",
        ] {
            assert_eq!(picked_by(own).when, When::Cron, "{own}");
        }
    }
}
