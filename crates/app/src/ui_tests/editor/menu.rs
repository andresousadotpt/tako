use gpui::{Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, TestAppContext};
use gpui::{VisualTestContext, point, px};

use super::Repo;

pub fn right_click_in_the_text(repo: &Repo, cx: &mut TestAppContext) {
    let mut window = VisualTestContext::from_window(repo.harness.window(cx).into(), cx);
    let text = window.debug_bounds("editor-text").expect("no text");
    let position = text.origin + point(px(80.), px(20.));
    window.simulate_mouse_move(position, None, Modifiers::none());
    window.simulate_event(MouseDownEvent {
        button: MouseButton::Right,
        position,
        modifiers: Modifiers::none(),
        click_count: 1,
        first_mouse: false,
    });
    window.simulate_event(MouseUpEvent {
        button: MouseButton::Right,
        position,
        modifiers: Modifiers::none(),
        click_count: 1,
    });
    cx.run_until_parked();
}

#[gpui::test]
fn the_menu_cuts_and_pastes(cx: &mut TestAppContext) {
    let repo = Repo::with_two_files(cx);
    repo.click("path-0-0", cx);
    repo.press("cmd-a", cx);
    right_click_in_the_text(&repo, cx);
    assert!(repo.sees("editor-menu", cx));
    repo.click("editor-cut", cx);
    assert!(!repo.sees("editor-menu", cx));
    assert_eq!(repo.text(cx).as_deref(), Some(""));
    right_click_in_the_text(&repo, cx);
    repo.click("editor-paste", cx);
    assert_eq!(repo.text(cx).as_deref(), Some("one\ntwo\nthree\n"));
}

#[gpui::test]
fn cut_does_nothing_with_no_selection(cx: &mut TestAppContext) {
    let repo = Repo::with_two_files(cx);
    repo.click("path-0-0", cx);
    right_click_in_the_text(&repo, cx);
    repo.click("editor-cut", cx);
    assert!(repo.sees("editor-menu", cx));
    repo.press("escape", cx);
    assert!(!repo.sees("editor-menu", cx));
    repo.type_text("x", cx);
    assert_eq!(repo.unsaved(cx), ["lib/net.ts"]);
}
