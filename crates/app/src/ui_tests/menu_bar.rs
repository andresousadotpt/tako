#[cfg(debug_assertions)]
mod real_takod;

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{Entity, TestAppContext};
use serde_json::{Value, json};
use tako_protocol::method;
use tako_protocol::types::{SessionId, SessionState, SessionSummary};
use tako_testkit::FakeTakod;

use super::bots_page::{changed, last, watcher_id, with_bots};
use super::flash_round::choice_item;
use super::{Harness, ask, asked_to_run, claude_options, close, listed_arm, ready_agent, session};
use crate::bots_page::samples;
use crate::menu_bar::click::{MenuCommand, run};
use crate::menu_bar::model::{Dots, Line, Row};
use crate::menu_bar::source::{MenuBar, MenuChanged};
use crate::menu_bar::{self, setting};
use crate::pages::Page;
use crate::shell;
use crate::workspace::Selection;

const API: &str = "api";
const ARM: &str = "writer-1";

fn in_state(id: &str, state: SessionState) -> SessionSummary {
    SessionSummary {
        state,
        ..session(id, &format!("/w/{id}"))
    }
}

fn info(in_turn: bool) -> Value {
    json!({
        "session": API, "folders": ["/w/api"], "repos": [], "mode": "ask", "model": null,
        "arms": [listed_arm(ARM, "claude-code", in_turn)], "task": null,
    })
}

fn at_work() -> Arc<FakeTakod> {
    let takod = FakeTakod::new();
    takod.set_sessions(vec![in_state(API, SessionState::Running)]);
    takod.set_reply(method::SESSION_GET, info(true));
    let agents = json!({"agents": [ready_agent("claude-code")]});
    takod.set_reply(method::AGENT_LIST, agents);
    takod.set_reply(method::ARM_HISTORY, json!({"updates": []}));
    takod.set_reply(method::PRACTICE_QUICK_ITEM, choice_item("one"));
    takod
}

fn ran(state: &str) -> Value {
    let newest = samples::run(state, "2026-12-18T11:58:00Z");
    let bot = samples::bot(None, "pr-watcher", "Watch my open PRs.");
    samples::with(bot, json!({ "newest": newest }))
}

struct Menu {
    harness: Harness,
    menu: Entity<MenuBar>,
    changes: Rc<Cell<usize>>,
}

impl Menu {
    fn start(takod: Arc<FakeTakod>, cx: &mut TestAppContext) -> Menu {
        let harness = Harness::start_with(cx, takod, true);
        let menu = cx.update(menu_bar::follow_takod);
        let changes = Rc::new(Cell::new(0));
        let counted = changes.clone();
        cx.update(|cx| {
            let count = move |_, _: &MenuChanged, _: &mut gpui::App| counted.set(counted.get() + 1);
            cx.subscribe(&menu, count).detach();
        });
        let menu = Menu {
            harness,
            menu,
            changes,
        };
        menu.wait(1, cx);
        menu.wait(1, cx);
        menu
    }

    fn wait(&self, seconds: u64, cx: &mut TestAppContext) {
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_secs(seconds));
        cx.run_until_parked();
    }

    fn gets_asked(&self, cx: &mut TestAppContext) {
        let prompts = json!({ "permissions": [a_prompt()] });
        self.harness
            .takod
            .set_reply(method::PERMISSION_LIST, prompts);
        ask(&self.harness, a_prompt(), cx);
    }

    fn close_the_window(&self, cx: &mut TestAppContext) {
        let window = self.harness.window(cx);
        cx.simulate_keystrokes(window.into(), "cmd-w");
        cx.run_until_parked();
        assert!(cx.update(|cx| shell::window(cx)).is_none());
    }

    fn lines(&self, cx: &mut TestAppContext) -> Vec<Line> {
        self.menu.read_with(cx, |menu, _| {
            let rows = menu.model().rows.iter();
            rows.filter_map(|row| match row {
                Row::Line(_, line) => Some(line.clone()),
                _ => None,
            })
            .collect()
        })
    }

    fn titles(&self, cx: &mut TestAppContext) -> Vec<String> {
        let titles = self.lines(cx).into_iter().map(|line| line.title);
        titles.collect()
    }

    fn headers(&self, cx: &mut TestAppContext) -> Vec<&'static str> {
        self.menu.read_with(cx, |menu, _| {
            let rows = menu.model().rows.iter();
            rows.filter_map(|row| match row {
                Row::Header(text) => Some(*text),
                _ => None,
            })
            .collect()
        })
    }

    fn dots(&self, cx: &mut TestAppContext) -> (usize, bool) {
        self.menu.read_with(cx, |menu, _| {
            let Dots { working, needs_you } = menu.model().dots;
            (working, needs_you)
        })
    }

    fn click(&self, title: &str, cx: &mut TestAppContext) {
        let lines = self.lines(cx);
        let line = lines.iter().find(|line| line.title == title);
        let line = line.unwrap_or_else(|| panic!("{title} isn't in the menu: {lines:?}"));
        self.run(MenuCommand::Open(line.opens.clone()), cx);
    }

    fn run(&self, command: MenuCommand, cx: &mut TestAppContext) {
        cx.update(|cx| run(command, &self.menu, cx));
        cx.run_until_parked();
    }
}

fn a_prompt() -> Value {
    asked_to_run("p1", ARM, claude_options())
}

#[gpui::test]
fn the_menu_shows_what_needs_you_and_what_works(cx: &mut TestAppContext) {
    let takod = at_work();
    takod.set_reply(method::BOT_LIST, samples::list(vec![ran("stuck")]));
    let menu = Menu::start(takod, cx);
    assert_eq!(menu.headers(cx), ["Needs you", "Working", "While you wait"]);
    let question = "How many times does sleep() run?";
    assert_eq!(menu.titles(cx), ["pr-watcher is stuck", "api", question]);
    let aside = menu.lines(cx)[1].aside.clone();
    assert_eq!(aside.as_deref(), Some("1 arm working"));
    assert_eq!(menu.dots(cx), (1, true));

    menu.gets_asked(cx);
    menu.wait(1, cx);
    let asks = "writer-1 (Claude Code) wants to run pnpm test sync";
    assert_eq!(menu.titles(cx)[0], asks);
}

#[gpui::test]
fn with_nothing_at_work_the_menu_says_nothing_runs(cx: &mut TestAppContext) {
    let menu = Menu::start(FakeTakod::new(), cx);
    assert_eq!(menu.headers(cx), ["Nothing runs"]);
    assert_eq!(menu.dots(cx), (0, false));
    assert_eq!(menu.harness.calls_to(method::PRACTICE_QUICK_ITEM), 0);
    menu.harness.set_reachable(false);
    menu.harness.takod.close();
    menu.wait(1, cx);
    assert_eq!(menu.headers(cx), ["tako isn't connected"]);
}

#[gpui::test]
fn a_bot_that_gets_stuck_shows_with_the_window_closed_and_a_click_opens_it(
    cx: &mut TestAppContext,
) {
    let other = samples::bot(None, "fix-ci", "Fix CI.");
    let menu = Menu::start(with_bots(vec![other.clone(), ran("working")]), cx);
    menu.close_the_window(cx);
    changed(&menu.harness, vec![other, ran("stuck")], cx);
    menu.wait(1, cx);
    menu.click("pr-watcher is stuck", cx);
    assert_eq!(menu.harness.selection(cx), Selection::Page(Page::Bots));
    menu.harness.click("stop-the-stuck-bot", cx);
    assert_eq!(last(&menu.harness, method::BOT_STOP), watcher_id());
}

#[gpui::test]
fn a_click_on_a_permission_opens_its_session(cx: &mut TestAppContext) {
    let menu = Menu::start(at_work(), cx);
    menu.gets_asked(cx);
    menu.wait(1, cx);
    menu.close_the_window(cx);
    menu.click("writer-1 (Claude Code) wants to run pnpm test sync", cx);
    let api = Selection::Session(SessionId(API.to_string()));
    assert_eq!(menu.harness.selection(cx), api);
    assert!(menu.harness.is_on_screen("prompt-p1", cx));
}

#[gpui::test]
fn a_click_on_a_failed_schedule_opens_its_run(cx: &mut TestAppContext) {
    let menu = Menu::start(super::schedules_page::a_failed_backup(), cx);
    menu.click("backup failed", cx);
    assert_eq!(menu.harness.selection(cx), Selection::Page(Page::Schedules));
    assert!(menu.harness.is_on_screen("run-log", cx));
}

#[gpui::test]
fn a_click_on_a_session_that_is_gone_opens_tako(cx: &mut TestAppContext) {
    let menu = Menu::start(at_work(), cx);
    let old = menu.lines(cx)[0].opens.clone();
    menu.harness.takod.set_sessions(Vec::new());
    let connection = cx.update(|cx| shell::connection(cx));
    connection.update(cx, |connection, cx| connection.refresh(cx).detach());
    menu.wait(1, cx);
    menu.close_the_window(cx);
    menu.run(MenuCommand::Open(old), cx);
    assert_eq!(menu.harness.selection(cx), Selection::Home);
}

#[gpui::test]
fn a_click_on_the_practice_item_starts_a_round_with_it(cx: &mut TestAppContext) {
    let menu = Menu::start(at_work(), cx);
    menu.close_the_window(cx);
    menu.click("How many times does sleep() run?", cx);
    let api = Selection::Session(SessionId(API.to_string()));
    assert_eq!(menu.harness.selection(cx), api);
    assert!(menu.harness.is_on_screen("flash-round", cx));
    assert_eq!(menu.harness.calls_to(method::PRACTICE_OFFER), 0);
    super::buttons::press(&menu.harness, "1", cx);
    let answered = last(&menu.harness, method::PRACTICE_ANSWER);
    assert_eq!(answered["item"]["name"], "one");
    assert_eq!(answered["flash_round"], API);
}

#[gpui::test]
fn the_round_waits_behind_a_question_of_the_session(cx: &mut TestAppContext) {
    let menu = Menu::start(at_work(), cx);
    menu.gets_asked(cx);
    menu.wait(1, cx);
    menu.click("How many times does sleep() run?", cx);
    assert!(menu.harness.is_on_screen("prompt-p1", cx));
    assert!(!menu.harness.is_on_screen("flash-round", cx));
    close(&menu.harness, "p1", cx);
    assert!(menu.harness.is_on_screen("flash-round", cx));
}

#[gpui::test]
fn the_practice_line_goes_away_with_its_setting_or_when_the_arms_are_done(cx: &mut TestAppContext) {
    let menu = Menu::start(at_work(), cx);
    assert!(menu.headers(cx).contains(&"While you wait"));
    let question = menu.lines(cx).pop().unwrap().opens;
    let set = |value: &str, cx: &mut TestAppContext| {
        let settings = json!({ setting::SETTING: value });
        let settings = settings.as_object().cloned().unwrap();
        menu.harness.takod.set_settings_file(settings);
        let keys = json!({"keys": [[setting::SETTING]]});
        let takod = &menu.harness.takod;
        takod.notify_app(method::SETTINGS_CHANGED, Some(keys));
        menu.wait(1, cx);
        menu.wait(1, cx);
    };
    set("off", cx);
    assert_eq!(menu.headers(cx), ["Working"]);
    set("on", cx);
    assert!(menu.headers(cx).contains(&"While you wait"));
    let ended = json!({"arm": ARM, "stop_reason": "end_turn"});
    let takod = &menu.harness.takod;
    takod.notify_app(method::ARM_TURN_ENDED, Some(ended));
    menu.wait(1, cx);
    assert!(!menu.headers(cx).contains(&"While you wait"));
    menu.run(MenuCommand::Open(question), cx);
    assert_eq!(menu.harness.selection(cx), Selection::Page(Page::Practice));
}

#[gpui::test]
fn the_menu_changes_at_most_once_a_second_and_rests_while_nothing_changes(cx: &mut TestAppContext) {
    let menu = Menu::start(at_work(), cx);
    menu.wait(1, cx);
    let before = menu.changes.get();
    for count in 0..6 {
        let state = if count % 2 == 0 { "stuck" } else { "working" };
        changed(&menu.harness, vec![ran(state)], cx);
    }
    assert!(menu.changes.get() <= before + 1);
    menu.wait(1, cx);
    assert_eq!(menu.headers(cx)[0], "Working");

    menu.wait(1, cx);
    let (calls, changes) = (menu.harness.takod.calls(), menu.changes.get());
    menu.close_the_window(cx);
    menu.wait(3600, cx);
    assert_eq!(menu.harness.takod.calls(), calls);
    assert_eq!(menu.changes.get(), changes);
}

#[gpui::test]
fn stop_all_and_quit_in_the_menu_stops_takod_then_quits(cx: &mut TestAppContext) {
    let menu = Menu::start(at_work(), cx);
    menu.close_the_window(cx);
    menu.run(MenuCommand::StopAllAndQuit, cx);
    assert_eq!(menu.harness.calls_to(method::STOP_ALL), 1);
    assert_eq!(menu.harness.quits.get(), 1);
}
