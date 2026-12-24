use gpui::{Modifiers, MouseMoveEvent};

use super::super::API_WORKTREE;
use super::*;

const WEB_FOLDER: &str = "/Users/example/repos/web";

fn running(id: &str, program: &str) -> Value {
    let mut terminal = terminal(id);
    terminal["program"] = json!(program);
    terminal
}

fn many(count: usize) -> Vec<Value> {
    (1..=count).map(|id| terminal(&id.to_string())).collect()
}

fn point_at(harness: &Harness, selector: &'static str, cx: &mut TestAppContext) {
    let mut window = VisualTestContext::from_window(harness.window(cx).into(), cx);
    let position = window.debug_bounds(selector).unwrap().center();
    window.simulate_event(MouseMoveEvent {
        position,
        pressed_button: None,
        modifiers: Modifiers::none(),
    });
    cx.run_until_parked();
}

fn closed(harness: &Harness) -> Vec<Value> {
    let closed = harness.takod.sent(method::TERMINAL_CLOSE);
    closed
        .into_iter()
        .map(|params| params["terminal"].clone())
        .collect()
}

fn open_two(cx: &mut TestAppContext) -> Harness {
    let harness = open_with("first", &[terminal("1"), terminal("2")], cx);
    harness.connector.set_output("2", "second");
    harness.click("terminal-item-0", cx);
    wait_for_text(&harness, "first", cx);
    harness
}

#[gpui::test]
fn picking_a_terminal_shows_it_and_gives_it_the_keys(cx: &mut TestAppContext) {
    let harness = open_two(cx);
    harness.click("terminal-item-1", cx);
    wait_for_text(&harness, "second", cx);
    press(&harness, "x", cx);
    assert_eq!(typed(&harness, 1), "x");
}

#[gpui::test]
fn the_cross_shows_on_the_picked_one_and_under_the_pointer(cx: &mut TestAppContext) {
    let harness = open_two(cx);
    assert!(harness.is_on_screen("terminal-cross-0", cx));
    assert!(!harness.is_on_screen("terminal-cross-1", cx));
    point_at(&harness, "terminal-item-1", cx);
    assert!(harness.is_on_screen("terminal-cross-1", cx));
    harness.click("terminal-cross-1", cx);
    assert_eq!(closed(&harness), ["2"]);
    assert!(shown_text(&harness, cx).contains("first"));
}

#[gpui::test]
fn a_shell_with_nothing_running_closes_at_once(cx: &mut TestAppContext) {
    let harness = open_two(cx);
    let lists_before = harness.calls_to(method::TERMINAL_LIST);
    harness.click("terminal-cross-0", cx);
    assert_eq!(harness.calls_to(method::TERMINAL_LIST), lists_before + 1);
    assert!(!harness.is_on_screen("close-question", cx));
    assert_eq!(closed(&harness), ["1"]);
}

#[gpui::test]
fn closing_asks_about_a_program_that_started_later(cx: &mut TestAppContext) {
    let harness = open_two(cx);
    harness.takod.set_reply(
        method::TERMINAL_LIST,
        json!({"terminals": [running("1", "node"), terminal("2")]}),
    );
    harness.click("terminal-cross-0", cx);
    assert!(harness.is_on_screen("close-question", cx));
    press(&harness, "cmd-k", cx);
    assert!(!harness.is_on_screen("palette-overlay", cx));
    press(&harness, "escape", cx);
    assert!(!harness.is_on_screen("close-question", cx));
    assert!(closed(&harness).is_empty());
    press(&harness, "y", cx);
    assert_eq!(typed(&harness, 1), "y");

    harness.click("terminal-cross-0", cx);
    harness.click("close-and-stop", cx);
    assert_eq!(closed(&harness), ["1"]);
    assert!(!harness.is_on_screen("close-question", cx));
}

#[gpui::test]
fn the_question_goes_away_when_the_shell_ends(cx: &mut TestAppContext) {
    let harness = open_two(cx);
    let still_runs = [running("1", "node"), running("2", "node")];
    harness
        .takod
        .set_reply(method::TERMINAL_LIST, json!({"terminals": still_runs}));
    point_at(&harness, "terminal-item-1", cx);
    harness.click("terminal-cross-1", cx);
    assert!(harness.is_on_screen("close-question", cx));
    notify(
        &harness,
        &[running("1", "node"), ended("2", &json!({"code": 1}))],
        cx,
    );
    assert!(!harness.is_on_screen("close-question", cx));
    assert!(closed(&harness).is_empty());
}

#[gpui::test]
fn what_doesnt_fit_is_in_the_list(cx: &mut TestAppContext) {
    let harness = open_with("first", &many(30), cx);
    assert!(harness.is_on_screen("more-terminals", cx));
    assert!(harness.is_on_screen("plus-new", cx));
    assert!(harness.fits_the_window("plus-new", cx));
    assert!(harness.is_on_screen("terminal-item-29", cx));
    assert!(!harness.is_on_screen("terminal-item-28", cx));

    harness.click("more-terminals", cx);
    assert!(harness.fits_the_window("terminal-menu", cx));
    harness.click("terminal-row-0", cx);
    assert!(!harness.is_on_screen("terminal-menu", cx));
    wait_for_text(&harness, "first", cx);
    assert!(!harness.is_on_screen("terminal-item-29", cx));
}

#[gpui::test]
fn the_pointer_doesnt_change_which_ones_fit(cx: &mut TestAppContext) {
    for count in 5..12 {
        let harness = open_with("first", &many(count), cx);
        let shown = |cx: &mut TestAppContext| {
            let places = ["terminal-item-2", "terminal-item-3", "terminal-item-4"];
            let rest = ["terminal-item-5", "terminal-item-6", "more-terminals"];
            places
                .into_iter()
                .chain(rest)
                .map(|name| harness.is_on_screen(name, cx))
                .collect::<Vec<_>>()
        };
        let before = shown(cx);
        point_at(&harness, "terminal-item-0", cx);
        assert!(harness.is_on_screen("terminal-cross-0", cx));
        assert_eq!(shown(cx), before, "{count} terminals");
        assert!(harness.fits_the_window("plus-new", cx));
    }
}

#[gpui::test]
fn a_terminal_closes_from_the_list(cx: &mut TestAppContext) {
    let harness = open_with("first", &many(30), cx);
    harness.click("more-terminals", cx);
    point_at(&harness, "terminal-row-2", cx);
    harness.click("terminal-row-cross-2", cx);
    assert_eq!(closed(&harness), ["3"]);
}

#[gpui::test]
fn new_lists_the_folders_and_the_worktrees(cx: &mut TestAppContext) {
    let harness = open_two(cx);
    harness.click("plus-new", cx);
    assert!(harness.is_on_screen("folder-row-0", cx));
    harness.click("folder-row-1", cx);
    assert!(!harness.is_on_screen("terminal-menu", cx));
    let params = harness.takod.sent(method::TERMINAL_OPEN).pop().unwrap();
    assert_eq!(params["start"]["kind"], "shell");
    assert_ne!(params["start"]["folder"], API_FOLDER);
}

#[gpui::test]
fn new_leaves_out_an_arm_with_no_worktree(cx: &mut TestAppContext) {
    let takod = takod_with(&[terminal("1")]);
    let mut failed = listed_arm("reader", "claude-code", false);
    failed["state"] = json!("failed");
    failed["worktree"] = json!(null);
    failed["branch"] = json!(null);
    let writer = listed_arm("writer", "claude-code", false);
    takod.set_reply(method::SESSION_GET, api_session(vec![failed, writer]));
    cx.executor().allow_parking();
    let harness = Harness::start_with(cx, takod, true);
    harness.click("session-api", cx);
    show_the_tab(&harness, cx);
    harness.click("plus-new", cx);
    assert!(harness.is_on_screen("folder-row-1", cx));
    assert!(!harness.is_on_screen("folder-row-2", cx));
    harness.click("folder-row-1", cx);
    let params = harness.takod.sent(method::TERMINAL_OPEN).pop().unwrap();
    let folder = format!("{API_WORKTREE}/writer");
    assert_eq!(params["start"]["folder"], folder);
}

#[gpui::test]
fn the_empty_diff_tab_opens_one_more_terminal(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let takod = takod_with(&[terminal("7")]);
    takod.set_reply(method::WORKTREE_WATCH, json!({"worktrees": []}));
    let harness = Harness::start_with(cx, takod, true);
    harness.click("session-api", cx);
    harness.click("new-terminal-from-diff", cx);
    assert!(harness.is_on_screen("terminal-tab", cx));
    assert_eq!(harness.calls_to(method::TERMINAL_OPEN), 1);
    assert!(harness.is_on_screen("terminal-item-1", cx));
}

#[gpui::test]
fn escape_and_a_click_outside_close_the_menu(cx: &mut TestAppContext) {
    let harness = open_two(cx);
    harness.click("plus-new", cx);
    press(&harness, "escape", cx);
    assert!(!harness.is_on_screen("terminal-menu", cx));
    press(&harness, "x", cx);
    assert_eq!(typed(&harness, 1), "x");

    harness.click("plus-new", cx);
    harness.click("terminal-item-1", cx);
    assert!(!harness.is_on_screen("terminal-menu", cx));
    assert!(shown_text(&harness, cx).contains("first"));
}

#[gpui::test]
fn the_palette_closes_the_menu_and_gives_the_keys_back(cx: &mut TestAppContext) {
    let harness = open_two(cx);
    harness.click("plus-new", cx);
    press(&harness, "cmd-k", cx);
    assert!(!harness.is_on_screen("terminal-menu", cx));
    assert!(harness.is_on_screen("palette-overlay", cx));
    press(&harness, "a", cx);
    press(&harness, "escape", cx);
    press(&harness, "escape", cx);
    assert!(!harness.is_on_screen("palette-overlay", cx));
    press(&harness, "x", cx);
    assert_eq!(typed(&harness, 1), "x");
}

#[gpui::test]
fn another_folder_leaves_out_the_first_one(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let takod = takod_with(&[]);
    let mut opened = api_session(vec![listed_arm("writer", "claude-code", false)]);
    opened["folders"] = json!([API_FOLDER, WEB_FOLDER]);
    takod.set_reply(method::SESSION_GET, opened);
    let harness = Harness::start_with(cx, takod, true);
    harness.click("session-api", cx);
    show_the_tab(&harness, cx);
    harness.click("another-folder", cx);
    harness.click("folder-row-0", cx);
    let params = harness.takod.sent(method::TERMINAL_OPEN).pop().unwrap();
    assert_eq!(params["start"]["folder"], WEB_FOLDER);
}
