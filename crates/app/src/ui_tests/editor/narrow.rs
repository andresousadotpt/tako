use gpui::{px, size};

use super::*;

pub const NARROW: f32 = 1_179.;
pub const WIDE: f32 = 1_180.;

impl Repo {
    pub fn resize(&self, width: f32, cx: &mut TestAppContext) {
        let window = self.harness.window(cx).into();
        VisualTestContext::from_window(window, cx).simulate_resize(size(px(width), px(780.)));
        cx.run_until_parked();
    }
}

fn narrow(cx: &mut TestAppContext) -> Repo {
    let repo = Repo::with_two_files(cx);
    repo.resize(NARROW, cx);
    repo
}

#[gpui::test]
fn a_file_opens_in_the_threads_place(cx: &mut TestAppContext) {
    let repo = narrow(cx);
    assert!(!repo.sees("editor-tab", cx));
    repo.click("path-0-0", cx);
    assert!(repo.sees("editor", cx));
    assert!(!repo.sees("transcript", cx));
    assert!(!repo.sees("expand-editor", cx));
    assert!(!repo.sees("diff-tab", cx));
    repo.click("thread-tab", cx);
    assert!(repo.sees("transcript", cx));
    assert!(!repo.sees("editor", cx));
    repo.click("editor-tab", cx);
    assert!(repo.sees("editor", cx));
    assert!(!repo.sees("transcript", cx));
}

#[gpui::test]
fn the_tab_shows_unsaved_text_and_the_caret_stays(cx: &mut TestAppContext) {
    let repo = narrow(cx);
    repo.click("path-0-0", cx);
    assert!(!repo.sees("editor-tab-unsaved", cx));
    repo.type_text("mine ", cx);
    assert!(repo.sees("editor-tab-unsaved", cx));
    repo.click("thread-tab", cx);
    assert!(repo.sees("editor-tab-unsaved", cx));
    repo.type_text("to the arm", cx);
    assert_eq!(repo.text(cx).as_deref(), Some("one\nmine two\nthree\n"));
    repo.click("editor-tab", cx);
    repo.type_text("own ", cx);
    let text = repo.text(cx);
    assert_eq!(text.as_deref(), Some("one\nmine own two\nthree\n"));
}

#[gpui::test]
fn a_path_in_the_thread_brings_the_editor_to_the_front(cx: &mut TestAppContext) {
    let repo = narrow(cx);
    repo.click("path-0-0", cx);
    repo.click("thread-tab", cx);
    repo.click("path-0-1", cx);
    assert!(repo.sees("editor", cx));
    assert_eq!(repo.text(cx).as_deref(), Some("sleep\n"));
}

#[gpui::test]
fn closing_the_file_removes_the_tabs(cx: &mut TestAppContext) {
    let repo = narrow(cx);
    repo.click("path-0-0", cx);
    repo.click("close-editor", cx);
    assert!(repo.sees("transcript", cx));
    assert!(!repo.sees("editor-tab", cx));
}

#[gpui::test]
fn cmd_w_in_the_thread_asks_about_the_open_file(cx: &mut TestAppContext) {
    let repo = narrow(cx);
    repo.click("path-0-0", cx);
    repo.type_text("mine ", cx);
    repo.click("thread-tab", cx);
    repo.press("cmd-w", cx);
    assert_eq!(repo.asks_about(cx), ["lib/net.ts"]);
}

#[gpui::test]
fn a_wide_window_shows_both_again(cx: &mut TestAppContext) {
    let repo = narrow(cx);
    repo.click("path-0-0", cx);
    repo.click("thread-tab", cx);
    repo.resize(WIDE, cx);
    assert!(repo.sees("transcript", cx));
    assert!(repo.sees("editor", cx));
    assert!(!repo.sees("editor-tab", cx));
}

#[gpui::test]
fn a_session_you_come_back_to_starts_with_its_thread(cx: &mut TestAppContext) {
    let repo = narrow(cx);
    repo.click("path-0-0", cx);
    repo.click("new-session", cx);
    repo.click("session-api", cx);
    assert!(repo.sees("transcript", cx));
    assert!(repo.sees("editor-tab", cx));
}
