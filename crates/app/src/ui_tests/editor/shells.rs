use std::time::Duration;

use super::super::{mismatch, shell_status};
use super::narrow::NARROW;
use super::*;
use crate::editor::view::OpenInEditor;
use crate::link_state::LinkState;
use crate::side_pane::Tab;

fn with_unsaved_text_and_a_shell(cx: &mut TestAppContext) -> Repo {
    let repo = with_a_shell(cx);
    pick_the_terminal(&repo, cx);
    assert!(shows_a_shell(&repo, cx));
    repo.click("path-0-0", cx);
    repo.type_text("mine ", cx);
    repo
}

fn with_a_shell(cx: &mut TestAppContext) -> Repo {
    cx.executor().allow_parking();
    let repo = Repo::with_two_files(cx);
    let shell = json!({
        "terminal": "1",
        "session": "api",
        "folder": repo.folder,
        "arm": null,
        "title": "zsh",
        "program": "node",
        "exit": null,
    });
    let terminals = json!({"session": "api", "terminals": [shell]});
    let takod = &repo.harness.takod;
    takod.set_reply(method::TERMINAL_LIST, terminals.clone());
    takod.notify_app(method::TERMINAL_CHANGED, Some(terminals));
    cx.run_until_parked();
    repo
}

fn open_a_file_from_the_terminal(repo: &Repo, cx: &mut TestAppContext) {
    pick_the_terminal(repo, cx);
    assert!(shows_a_shell(repo, cx));
    let file = OpenInEditor {
        path: repo.file("lib/net.ts"),
        line: None,
    };
    repo.harness
        .window(cx)
        .update(cx, |workspace, window, cx| {
            workspace
                .session_view()
                .update(cx, |view, cx| view.open_file(file, window, cx))
        })
        .unwrap();
    cx.run_until_parked();
    assert!(!shows_a_shell(repo, cx));
}

fn pick_the_terminal(repo: &Repo, cx: &mut TestAppContext) {
    repo.harness
        .window(cx)
        .update(cx, |workspace, _, cx| {
            let pane = workspace.session_view().read(cx).side_pane().clone();
            pane.update(cx, |pane, cx| pane.pick(Tab::Terminal, cx));
        })
        .unwrap();
    cx.run_until_parked();
}

fn shows_a_shell(repo: &Repo, cx: &mut TestAppContext) -> bool {
    repo.harness
        .window(cx)
        .read_with(cx, |workspace, cx| {
            let pane = workspace.session_view().read(cx).side_pane();
            pane.read(cx).terminal().read(cx).picked_view().is_some()
        })
        .unwrap()
}

fn update_the_app(repo: &Repo, cx: &mut TestAppContext) {
    let takod = &repo.harness.takod;
    takod.fail_hello_with(mismatch(0));
    takod.set_status(shell_status());
    takod.close();
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_secs(5));
    cx.run_until_parked();
    assert_eq!(repo.harness.state(cx), LinkState::WaitingForRestartAnswer);
}

fn stops_no_shell(repo: &Repo) -> bool {
    let stops = [
        method::TERMINAL_CLOSE,
        method::QUIT_WHEN_IDLE,
        method::STOP_ALL,
    ];
    stops
        .into_iter()
        .all(|stop| repo.harness.calls_to(stop) == 0)
}

#[gpui::test]
fn quitting_asks_about_the_text_and_leaves_the_shell_running(cx: &mut TestAppContext) {
    let repo = with_unsaved_text_and_a_shell(cx);
    repo.press("cmd-q", cx);
    assert_eq!(repo.asks_about(cx), ["lib/net.ts"]);
    assert_eq!(repo.harness.quits.get(), 0);
    repo.click("save-and-leave", cx);
    assert_eq!(repo.on_disk("lib/net.ts"), "one\nmine two\nthree\n");
    assert_eq!(repo.harness.quits.get(), 1);
    assert!(stops_no_shell(&repo));
}

#[gpui::test]
fn the_restart_question_waits_for_the_one_about_the_text(cx: &mut TestAppContext) {
    let repo = with_unsaved_text_and_a_shell(cx);
    repo.press("cmd-q", cx);
    update_the_app(&repo, cx);
    assert!(!repo.sees("restart-question", cx));
    repo.press("escape", cx);
    assert!(repo.asks_about(cx).is_empty());
    assert!(repo.sees("restart-question", cx));
    repo.press("escape", cx);
    assert_eq!(repo.harness.state(cx), LinkState::RestartPostponed);
    assert_eq!(repo.unsaved(cx), ["lib/net.ts"]);
    assert_eq!(repo.harness.quits.get(), 0);
    assert!(stops_no_shell(&repo));
}

#[gpui::test]
fn a_quit_asks_about_the_text_over_the_restart_question(cx: &mut TestAppContext) {
    let repo = with_unsaved_text_and_a_shell(cx);
    update_the_app(&repo, cx);
    assert!(repo.sees("restart-question", cx));
    repo.press("cmd-q", cx);
    assert_eq!(repo.asks_about(cx), ["lib/net.ts"]);
    repo.press("escape", cx);
    assert!(repo.asks_about(cx).is_empty());
    assert!(repo.sees("restart-question", cx));
    assert_eq!(repo.harness.state(cx), LinkState::WaitingForRestartAnswer);
    repo.press("cmd-q", cx);
    repo.click("dont-save", cx);
    assert_eq!(repo.harness.quits.get(), 1);
    assert!(stops_no_shell(&repo));
}

#[gpui::test]
fn a_restart_keeps_the_unsaved_text(cx: &mut TestAppContext) {
    let repo = with_unsaved_text_and_a_shell(cx);
    update_the_app(&repo, cx);
    repo.click("restart-now", cx);
    assert_eq!(repo.harness.calls_to(method::QUIT_WHEN_IDLE), 1);
    assert_eq!(repo.unsaved(cx), ["lib/net.ts"]);
}

#[gpui::test]
fn an_open_file_covers_the_terminal_until_you_close_it(cx: &mut TestAppContext) {
    let repo = with_unsaved_text_and_a_shell(cx);
    assert!(!shows_a_shell(&repo, cx));
    repo.press("cmd-w", cx);
    repo.click("dont-save", cx);
    assert!(!repo.sees("editor", cx));
    assert!(shows_a_shell(&repo, cx));
    assert!(stops_no_shell(&repo));
}

#[gpui::test]
fn in_a_narrow_window_the_terminal_comes_back_when_you_close_the_file(cx: &mut TestAppContext) {
    let repo = with_a_shell(cx);
    repo.resize(NARROW, cx);
    open_a_file_from_the_terminal(&repo, cx);
    assert!(!repo.sees("terminal-tab-button", cx));
    repo.click("close-editor", cx);
    assert!(shows_a_shell(&repo, cx));
}

#[gpui::test]
fn closing_the_file_from_the_thread_keeps_the_thread(cx: &mut TestAppContext) {
    let repo = with_a_shell(cx);
    repo.resize(NARROW, cx);
    open_a_file_from_the_terminal(&repo, cx);
    repo.click("thread-tab", cx);
    assert!(!shows_a_shell(&repo, cx));
    repo.press("cmd-w", cx);
    assert!(repo.sees("terminal-tab-button", cx));
    assert!(repo.sees("transcript", cx));
    assert!(!shows_a_shell(&repo, cx));
}
