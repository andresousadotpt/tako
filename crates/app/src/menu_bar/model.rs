use tako_protocol::bot::{Bot, BotRunState};
use tako_protocol::notifier::About;
use tako_protocol::schedule::Schedule;
use tako_protocol::types::{SessionId, SessionState};
use tako_terminal::visible;

use crate::labels::menu_bar as labels;
use crate::shortcut::keys::Keys;

const MOST_LINES: usize = 5;
const MOST_DOTS: usize = 5;
const MOST_CHARACTERS: usize = 60;
const MOST_IN_AN_ASIDE: usize = 30;

#[derive(Debug, Clone, PartialEq)]
pub enum Opens {
    Tako,
    About(About),
    ThePracticeItem,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub title: String,
    pub aside: Option<String>,
    pub opens: Opens,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dot {
    NeedsYou,
    Works,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Dots {
    pub working: usize,
    pub needs_you: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Row {
    Header(&'static str),
    Line(Option<Dot>, Line),
    Separator,
    OpenTako(Option<Keys>),
    StopAllAndQuit,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct MenuModel {
    pub rows: Vec<Row>,
    pub dots: Dots,
}

pub struct Asked {
    pub session: SessionId,
    pub what: String,
}

pub struct SeenSession {
    pub session: SessionId,
    pub title: String,
    pub state: SessionState,
    pub says: Option<String>,
}

#[derive(Default)]
pub struct Seen<'a> {
    pub is_connected: bool,
    pub permissions: Vec<Asked>,
    pub sessions: Vec<SeenSession>,
    pub bots: &'a [Bot],
    pub schedules: &'a [Schedule],
    pub question: Option<&'a str>,
    pub shortcut: Option<Keys>,
}

impl Line {
    fn new(title: &str, aside: Option<&str>, opens: Opens) -> Line {
        let aside = aside.map(|aside| one_line(aside, MOST_IN_AN_ASIDE));
        let taken = aside.as_ref().map_or(0, |aside| aside.chars().count());
        Line {
            title: one_line(title, MOST_CHARACTERS - taken),
            aside,
            opens,
        }
    }
}

enum Thing<'a> {
    Permission(&'a Asked),
    Session(&'a SeenSession),
    BotThatNeedsYou(&'a Bot, &'static str),
    WorkingBot(&'a Bot),
    FailedSchedule(&'a Schedule),
}

impl Thing<'_> {
    fn line(&self) -> Line {
        match self {
            Thing::Permission(asked) => {
                let session = About::Session(asked.session.clone());
                Line::new(&asked.what, None, Opens::About(session))
            }
            Thing::Session(seen) => {
                let session = About::Session(seen.session.clone());
                Line::new(&seen.title, seen.says.as_deref(), Opens::About(session))
            }
            Thing::BotThatNeedsYou(bot, what) => {
                line_of_a_bot(bot, &format!("{} {what}", bot.id.name))
            }
            Thing::WorkingBot(bot) => line_of_a_bot(bot, &bot.id.name),
            Thing::FailedSchedule(schedule) => {
                let about = About::Schedule(schedule.id.clone());
                let failed = labels::has_failed(&schedule.id.name);
                Line::new(&failed, Some(labels::SCHEDULE), Opens::About(about))
            }
        }
    }
}

impl Seen<'_> {
    pub fn menu(&self) -> MenuModel {
        let needs_you = self.needs_you();
        let working = self.working();
        let dots = Dots {
            working: working.len().min(MOST_DOTS),
            needs_you: !needs_you.is_empty(),
        };
        let mut rows = Vec::new();
        if !self.is_connected {
            rows.extend([Row::Header(labels::NOT_CONNECTED), Row::Separator]);
        } else if needs_you.is_empty() && working.is_empty() {
            rows.extend([Row::Header(labels::NOTHING_RUNS), Row::Separator]);
        }
        rows.extend(part(labels::NEEDS_YOU, Dot::NeedsYou, needs_you));
        rows.extend(part(labels::WORKING, Dot::Works, working));
        rows.extend(self.practice());
        rows.extend([
            Row::OpenTako(self.shortcut.clone()),
            Row::Separator,
            Row::StopAllAndQuit,
        ]);
        MenuModel { rows, dots }
    }

    fn needs_you(&self) -> Vec<Thing<'_>> {
        let permissions = self.permissions.iter().map(Thing::Permission);
        let sessions = self.sessions_that(SessionState::NeedsYou);
        let bots = self.bots.iter();
        let bots = bots
            .filter_map(|bot| Some(Thing::BotThatNeedsYou(bot, labels::what_a_bot_needs(bot)?)));
        let schedules = self.schedules.iter();
        let schedules = schedules.filter(|schedule| schedule.has_a_new_failure());
        permissions
            .chain(sessions)
            .chain(bots)
            .chain(schedules.map(Thing::FailedSchedule))
            .collect()
    }

    fn working(&self) -> Vec<Thing<'_>> {
        let works = |bot: &&Bot| {
            let newest = bot.newest.as_ref();
            newest.is_some_and(|run| run.state == BotRunState::Working)
        };
        let bots = self.bots.iter().filter(works);
        self.sessions_that(SessionState::Running)
            .chain(bots.map(Thing::WorkingBot))
            .collect()
    }

    fn sessions_that(&self, state: SessionState) -> impl Iterator<Item = Thing<'_>> {
        let sessions = self.sessions.iter();
        sessions
            .filter(move |seen| seen.state == state)
            .map(Thing::Session)
    }

    fn practice(&self) -> Vec<Row> {
        let Some(question) = self.question else {
            return Vec::new();
        };
        let line = Line::new(question, None, Opens::ThePracticeItem);
        vec![
            Row::Header(labels::WHILE_YOU_WAIT),
            Row::Line(None, line),
            Row::Separator,
        ]
    }
}

fn line_of_a_bot(bot: &Bot, title: &str) -> Line {
    let opens = Opens::About(About::Bot(bot.id.clone()));
    Line::new(title, Some(labels::BOT), opens)
}

fn part(header: &'static str, dot: Dot, things: Vec<Thing<'_>>) -> Vec<Row> {
    if things.is_empty() {
        return Vec::new();
    }
    let more = things.len().saturating_sub(MOST_LINES);
    let shown = things.iter().take(MOST_LINES);
    let lines = shown.map(|thing| Row::Line(Some(dot), thing.line()));
    let more = (more > 0).then(|| {
        let more = Line::new(&labels::more(more), None, Opens::Tako);
        Row::Line(None, more)
    });
    let header = [Row::Header(header)].into_iter();
    header
        .chain(lines)
        .chain(more)
        .chain([Row::Separator])
        .collect()
}

fn one_line(text: &str, most: usize) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    let text = visible(&words.join(" "));
    if text.chars().count() <= most {
        return text;
    }
    let start: String = text.chars().take(most - 1).collect();
    format!("{}…", start.trim_end())
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::bots_page::samples;

    fn bot(name: &str, changes: Value) -> Bot {
        let bot = samples::bot(None, name, "Watch my PRs.");
        serde_json::from_value(samples::with(bot, changes)).unwrap()
    }

    fn ran(name: &str, state: &str) -> Bot {
        let newest = samples::run(state, "2026-12-18T11:58:00Z");
        bot(name, json!({ "newest": newest }))
    }

    fn session(id: &str, title: &str, state: SessionState, says: Option<&str>) -> SeenSession {
        SeenSession {
            session: SessionId(id.to_string()),
            title: title.to_string(),
            state,
            says: says.map(str::to_string),
        }
    }

    fn connected<'a>() -> Seen<'a> {
        Seen {
            is_connected: true,
            ..Seen::default()
        }
    }

    fn shown(model: &MenuModel) -> Vec<String> {
        let show = |row: &Row| match row {
            Row::Header(text) => format!("# {text}"),
            Row::Separator => "-".to_string(),
            Row::OpenTako(_) => "Open tako".to_string(),
            Row::StopAllAndQuit => "Stop all and quit".to_string(),
            Row::Line(dot, line) => {
                let dot = match dot {
                    Some(Dot::NeedsYou) => "! ",
                    Some(Dot::Works) => "> ",
                    None => "",
                };
                let aside = line.aside.as_ref().map(|aside| format!(" | {aside}"));
                format!("{dot}{}{}", line.title, aside.unwrap_or_default())
            }
        };
        model.rows.iter().map(show).collect()
    }

    const END: [&str; 3] = ["Open tako", "-", "Stop all and quit"];

    fn with_the_end(rows: &[&str]) -> Vec<String> {
        rows.iter().chain(&END).map(ToString::to_string).collect()
    }

    #[test]
    fn what_needs_you_comes_first_and_permissions_before_all() {
        let bots = [
            ran("fix-ci", "stuck"),
            ran("pr-watcher", "working"),
            ran("idle", "done"),
        ];
        let seen = Seen {
            permissions: vec![Asked {
                session: SessionId("web".to_string()),
                what: "writer-1 (Claude Code) wants to run pnpm test sync".to_string(),
            }],
            sessions: vec![
                session(
                    "a",
                    "Fix flaky login test",
                    SessionState::Running,
                    Some("Tester · step 3 of 5"),
                ),
                session(
                    "b",
                    "Add idempotency keys",
                    SessionState::NeedsYou,
                    Some("Your guess waits"),
                ),
                session("c", "Rename users table", SessionState::Done, None),
            ],
            bots: &bots,
            question: Some("Why is pull() safe to retry?"),
            ..connected()
        };
        let menu = seen.menu();
        let expected = with_the_end(&[
            "# Needs you",
            "! writer-1 (Claude Code) wants to run pnpm test sync",
            "! Add idempotency keys | Your guess waits",
            "! fix-ci is stuck | Bot",
            "-",
            "# Working",
            "> Fix flaky login test | Tester · step 3 of 5",
            "> pr-watcher | Bot",
            "-",
            "# While you wait",
            "Why is pull() safe to retry?",
            "-",
        ]);
        assert_eq!(shown(&menu), expected);
        let dots = Dots {
            working: 2,
            needs_you: true,
        };
        assert_eq!(menu.dots, dots);
    }

    #[test]
    fn with_nothing_to_show_the_menu_says_why() {
        let nothing = connected().menu();
        assert_eq!(shown(&nothing), with_the_end(&["# Nothing runs", "-"]));
        assert_eq!(nothing.dots, Dots::default());
        let apart = Seen::default().menu();
        let expected = with_the_end(&["# tako isn't connected", "-"]);
        assert_eq!(shown(&apart), expected);
    }

    #[test]
    fn a_part_has_five_lines_and_then_says_how_many_more() {
        let sessions = (0..7)
            .map(|n| {
                session(
                    &n.to_string(),
                    &format!("Task {n}"),
                    SessionState::Running,
                    None,
                )
            })
            .collect();
        let seen = Seen {
            sessions,
            ..connected()
        };
        let menu = seen.menu();
        let rows = shown(&menu);
        assert_eq!(
            rows[1..7],
            [
                "> Task 0",
                "> Task 1",
                "> Task 2",
                "> Task 3",
                "> Task 4",
                "2 more…"
            ]
        );
        let Row::Line(None, more) = &menu.rows[6] else {
            panic!("no line says how many more");
        };
        assert_eq!(more.opens, Opens::Tako);
        assert_eq!(menu.dots.working, 5);
    }

    #[test]
    fn a_bot_needs_you_when_its_stuck_failed_or_paused() {
        let says = |bot: &Bot| labels::what_a_bot_needs(bot);
        assert_eq!(says(&ran("a", "stuck")), Some("is stuck"));
        assert_eq!(says(&ran("a", "failed")), Some("failed"));
        for quiet in ["done", "stopped", "working"] {
            assert_eq!(says(&ran("a", quiet)), None, "{quiet}");
        }
        let paused = json!({"paused": "It started 12 times in an hour."});
        assert_eq!(says(&bot("a", paused.clone())), Some("is paused"));
        let off = samples::with(paused, json!({"on": false}));
        assert_eq!(says(&bot("a", off)), None);
    }

    #[test]
    fn a_line_is_one_line_of_at_most_sixty_characters() {
        let long = "Rename the users table\nso that every service reads it from one place";
        let line = Line::new(long, Some("Plan ready"), Opens::Tako);
        assert_eq!(
            line.title,
            "Rename the users table so that every service read…"
        );
        let aside = line.aside.unwrap();
        assert_eq!(line.title.chars().count() + aside.chars().count(), 60);
        let hidden = Line::new("a\u{202e}b", None, Opens::Tako);
        assert_eq!(hidden.title, "a<U+202E>b");
    }
}
