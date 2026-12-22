use std::io::{Read, Write};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::{Duration, Instant};

use gpui::{
    AppContext, ClipboardItem, Entity, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent,
    Pixels, Point, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext, point, px,
};
use serde_json::{Value, json};
use tako_protocol::method;
use tako_terminal::Cell;
use tako_testkit::FakeTakod;

use super::{API_FOLDER, Harness, api_session, listed_arm, ready_agent, session};
use crate::side_pane::Tab;
use crate::terminal_tab::{TerminalTab, TerminalView};

mod attached;
mod clipboard;
mod composing;
mod errors;
mod links;
mod mouse;
mod reading;
#[cfg(debug_assertions)]
mod real_shell;
mod several;

const WORKTREE: &str = "/w/api";
const LONGEST_WAIT: Duration = Duration::from_secs(10);

fn terminal(id: &str) -> Value {
    json!({
        "terminal": id,
        "session": "api",
        "folder": API_FOLDER,
        "arm": null,
        "title": "zsh",
        "program": null,
        "exit": null,
    })
}

fn ended(id: &str, exit: &Value) -> Value {
    let mut terminal = terminal(id);
    terminal["exit"] = exit.clone();
    terminal
}

fn changed_worktree() -> Value {
    json!({
        "worktree": WORKTREE,
        "session": "api",
        "repo": "github.com/acme/api",
        "arms": ["writer"],
        "branch": "tako/api",
        "base": "a",
        "head": "b",
        "files": [{
            "path": "a.ts",
            "old_path": null,
            "status": "modified",
            "added": 1,
            "removed": 0,
            "uncommitted": true,
            "revision": 1,
        }],
        "more_files": 0,
        "revision": 1,
        "watching": "events",
        "read_at": "2026-12-21T12:04:00Z",
    })
}

fn takod_with(terminals: &[Value]) -> Arc<FakeTakod> {
    let takod = FakeTakod::new();
    takod.set_sessions(vec![session("api", API_FOLDER)]);
    takod.set_reply(
        method::SESSION_GET,
        api_session(vec![listed_arm("writer", "claude-code", false)]),
    );
    takod.set_reply(
        method::AGENT_LIST,
        json!({"agents": [ready_agent("claude-code")]}),
    );
    takod.set_reply(
        method::WORKTREE_WATCH,
        json!({"worktrees": [changed_worktree()]}),
    );
    takod.set_reply(method::TERMINAL_LIST, json!({"terminals": terminals}));
    takod
}

fn open_with(output: &str, terminals: &[Value], cx: &mut TestAppContext) -> Harness {
    cx.executor().allow_parking();
    let harness = Harness::start_with(cx, takod_with(terminals), true);
    harness.connector.set_output("1", output);
    harness.click("session-api", cx);
    show_the_tab(&harness, cx);
    harness
}

fn show_the_tab(harness: &Harness, cx: &mut TestAppContext) {
    harness
        .window(cx)
        .update(cx, |workspace, _, cx| {
            let pane = workspace.session_view().read(cx).side_pane().clone();
            pane.update(cx, |pane, cx| pane.pick(Tab::Terminal, cx));
        })
        .unwrap();
    cx.run_until_parked();
}

fn tab(harness: &Harness, cx: &mut TestAppContext) -> Entity<TerminalTab> {
    harness
        .window(cx)
        .read_with(cx, |workspace, cx| {
            let pane = workspace.session_view().read(cx).side_pane();
            pane.read(cx).terminal().clone()
        })
        .unwrap()
}

fn shown_text(harness: &Harness, cx: &mut TestAppContext) -> String {
    let tab = tab(harness, cx);
    text_of(&tab, cx)
}

fn text_of(tab: &Entity<TerminalTab>, cx: &mut TestAppContext) -> String {
    cx.read_entity(tab, |tab, cx| {
        let view = tab.picked_view()?;
        let live = view.read(cx).live()?;
        Some(live.read_screen(|screen| {
            let rows = (0..screen.rows.len()).map(|row| screen.row_text(row));
            rows.collect::<Vec<_>>().join("\n")
        }))
    })
    .unwrap_or_default()
}

fn wait_until(
    what: &str,
    cx: &mut TestAppContext,
    mut is_done: impl FnMut(&mut TestAppContext) -> bool,
) {
    let started = Instant::now();
    loop {
        cx.run_until_parked();
        if is_done(cx) {
            return;
        }
        assert!(started.elapsed() < LONGEST_WAIT, "{what} didn't happen");
        thread::sleep(Duration::from_millis(5));
    }
}

pub fn wait_for_text(harness: &Harness, text: &str, cx: &mut TestAppContext) {
    wait_until(text, cx, |cx| shown_text(harness, cx).contains(text));
}

fn wait_for(harness: &Harness, selector: &'static str, cx: &mut TestAppContext) {
    wait_until(selector, cx, |cx| harness.is_on_screen(selector, cx));
}

fn wait_until_gone(harness: &Harness, selector: &'static str, cx: &mut TestAppContext) {
    wait_until(selector, cx, |cx| !harness.is_on_screen(selector, cx));
}

pub fn typed(harness: &Harness, length: usize) -> String {
    let mut socket = harness
        .connector
        .last_shell(|shell| shell.socket.try_clone().unwrap());
    socket.set_read_timeout(Some(LONGEST_WAIT)).unwrap();
    let mut bytes = vec![0; length];
    socket
        .read_exact(&mut bytes)
        .expect("the shell got too few bytes");
    String::from_utf8(bytes).unwrap()
}

pub fn got_nothing(harness: &Harness) -> bool {
    let mut socket = harness
        .connector
        .last_shell(|shell| shell.socket.try_clone().unwrap());
    socket
        .set_read_timeout(Some(Duration::from_millis(100)))
        .unwrap();
    socket.read(&mut [0; 16]).is_err()
}

fn view(harness: &Harness, cx: &mut TestAppContext) -> Entity<TerminalView> {
    let tab = tab(harness, cx);
    cx.read_entity(&tab, |tab, _| tab.picked_view().cloned())
        .expect("no terminal is on screen")
}

fn place(
    harness: &Harness,
    column: u16,
    row: u16,
    into_column: f32,
    cx: &mut TestAppContext,
) -> Point<Pixels> {
    let view = view(harness, cx);
    cx.read_entity(&view, |view, _| {
        view.place_in(Cell { column, row }, into_column).unwrap()
    })
}

fn pointer(harness: &Harness, cx: &mut TestAppContext) -> VisualTestContext {
    let window = harness.window(cx);
    VisualTestContext::from_window(window.into(), cx)
}

fn hold(
    harness: &Harness,
    at: Point<Pixels>,
    click_count: usize,
    modifiers: Modifiers,
    cx: &mut TestAppContext,
) {
    pointer(harness, cx).simulate_event(MouseDownEvent {
        button: MouseButton::Left,
        position: at,
        modifiers,
        click_count,
        first_mouse: false,
    });
}

fn let_go(harness: &Harness, at: Point<Pixels>, modifiers: Modifiers, cx: &mut TestAppContext) {
    pointer(harness, cx).simulate_event(MouseUpEvent {
        button: MouseButton::Left,
        position: at,
        modifiers,
        click_count: 1,
    });
}

fn copied(cx: &mut TestAppContext) -> Option<String> {
    cx.read_from_clipboard().and_then(|item| item.text())
}

fn put_on_the_clipboard(text: &str, cx: &mut TestAppContext) {
    cx.write_to_clipboard(ClipboardItem::new_string(text.to_string()));
}

fn print(harness: &Harness, output: &str) {
    harness
        .connector
        .last_shell(|shell| shell.socket.write_all(output.as_bytes()).unwrap());
}

fn notify(harness: &Harness, terminals: &[Value], cx: &mut TestAppContext) {
    harness
        .takod
        .set_reply(method::TERMINAL_LIST, json!({"terminals": terminals}));
    harness.takod.notify_app(
        method::TERMINAL_CHANGED,
        Some(json!({"session": "api", "terminals": terminals})),
    );
    cx.run_until_parked();
}

fn scroll(harness: &Harness, distance: f32, cx: &mut TestAppContext) {
    let mut window = VisualTestContext::from_window(harness.window(cx).into(), cx);
    let screen = window.debug_bounds("terminal-screen").unwrap();
    window.simulate_event(ScrollEvent {
        position: screen.center(),
        delta: ScrollDelta::Pixels(point(px(0.), px(distance))),
        ..ScrollEvent::default()
    });
    cx.run_until_parked();
}

fn press(harness: &Harness, keys: &str, cx: &mut TestAppContext) {
    let window = harness.window(cx);
    cx.simulate_keystrokes(window.into(), keys);
    cx.run_until_parked();
}
