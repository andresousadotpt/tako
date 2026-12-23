use gpui::{
    Bounds, ClipboardItem, Modifiers, MouseButton, Pixels, Point, TestAppContext,
    VisualTestContext, point, px,
};

use super::{Harness, listed_arm, open_api_session};

const REPLY: &str = "entry-2";
const SECOND_REPLY: &str = "entry-3";
const THIRD_REPLY: &str = "entry-4";
const HALF_A_LINE: Pixels = px(8.);
const BEFORE: &str = "before";
const MESSAGE: &str = "**It failed.**\n\nError: The agent quit.\nFolder: ~/api\n\n\
    Log (last 2 lines):\n```text\nnpm start\nexit 1\n```\n";

fn on_screen(harness: &Harness, cx: &mut TestAppContext) -> VisualTestContext {
    VisualTestContext::from_window(harness.window(cx).into(), cx)
}

fn place_of(harness: &Harness, selector: &'static str, cx: &mut TestAppContext) -> Bounds<Pixels> {
    on_screen(harness, cx)
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("nothing on screen is named {selector}"))
}

fn start_of(bounds: Bounds<Pixels>) -> Point<Pixels> {
    point(bounds.left() + px(1.), bounds.top() + HALF_A_LINE)
}

fn end_of(bounds: Bounds<Pixels>) -> Point<Pixels> {
    point(bounds.right() - px(1.), bounds.bottom() - HALF_A_LINE)
}

fn drag(harness: &Harness, from: Point<Pixels>, to: Point<Pixels>, cx: &mut TestAppContext) {
    let mut window = on_screen(harness, cx);
    window.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    window.run_until_parked();
    window.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
    window.run_until_parked();
    window.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    window.run_until_parked();
}

fn drag_over(harness: &Harness, selector: &'static str, cx: &mut TestAppContext) {
    let bounds = place_of(harness, selector, cx);
    drag(harness, start_of(bounds), end_of(bounds), cx);
}

fn copied(harness: &Harness, cx: &mut TestAppContext) -> String {
    cx.write_to_clipboard(ClipboardItem::new_string(BEFORE.to_string()));
    let window = harness.window(cx);
    cx.simulate_keystrokes(window.into(), "cmd-c");
    cx.run_until_parked();
    let item = cx.read_from_clipboard().expect("the clipboard is empty");
    item.text().expect("the clipboard has no text")
}

fn with_a_reply(cx: &mut TestAppContext) -> Harness {
    open_api_session(vec![listed_arm("codex-1", "codex", false)], cx)
}

#[gpui::test]
fn a_drag_over_a_reply_selects_text_that_cmd_c_copies(cx: &mut TestAppContext) {
    let harness = with_a_reply(cx);
    drag_over(&harness, REPLY, cx);
    assert_eq!(copied(&harness, cx), "I found withRetry().");
}

#[gpui::test]
fn a_drag_over_part_of_a_reply_copies_only_that_part(cx: &mut TestAppContext) {
    let harness = with_a_reply(cx);
    harness.arm_says(" Look at this.", cx);
    harness.arm_says("First line.\n\nSecond line.\n\nThird line.", cx);
    let bounds = place_of(&harness, SECOND_REPLY, cx);
    let end = point(bounds.right() - px(1.), bounds.center().y);
    drag(&harness, start_of(bounds), end, cx);
    let text = copied(&harness, cx);
    assert!(text.starts_with("First line."), "{text}");
    assert!(text.trim_end().ends_with("Second line."), "{text}");
}

#[gpui::test]
fn a_drag_over_two_replies_copies_both(cx: &mut TestAppContext) {
    let harness = with_a_reply(cx);
    harness.arm_says(" Look at this.", cx);
    harness.arm_says("It retries twice.", cx);
    harness.arm_says("It has no tests.", cx);
    let from = start_of(place_of(&harness, SECOND_REPLY, cx));
    let to = end_of(place_of(&harness, THIRD_REPLY, cx));
    drag(&harness, from, to, cx);
    let text = copied(&harness, cx);
    let lines: Vec<&str> = text.lines().filter(|line| !line.is_empty()).collect();
    assert_eq!(lines, ["It retries twice.", "It has no tests."]);
}

#[gpui::test]
fn a_click_ends_the_selection(cx: &mut TestAppContext) {
    let harness = with_a_reply(cx);
    drag_over(&harness, REPLY, cx);
    harness.click(REPLY, cx);
    assert_eq!(copied(&harness, cx), BEFORE);
}

#[gpui::test]
fn a_drag_from_outside_the_thread_selects_nothing_in_it(cx: &mut TestAppContext) {
    let harness = with_a_reply(cx);
    let from = place_of(&harness, "session-api", cx).center();
    let to = end_of(place_of(&harness, REPLY, cx));
    drag(&harness, from, to, cx);
    assert_eq!(copied(&harness, cx), BEFORE);
}

#[gpui::test]
fn text_you_select_in_the_composer_comes_first(cx: &mut TestAppContext) {
    let harness = with_a_reply(cx);
    harness.click("composer-input", cx);
    let window = harness.window(cx);
    cx.simulate_input(window.into(), "Use jitter.");
    cx.simulate_keystrokes(window.into(), "cmd-a");
    assert_eq!(copied(&harness, cx), "Use jitter.");
    drag_over(&harness, REPLY, cx);
    assert_eq!(copied(&harness, cx), "I found withRetry().");
}

#[gpui::test]
fn the_facts_of_the_first_message_can_be_copied(cx: &mut TestAppContext) {
    let harness = Harness::with_a_first_message(MESSAGE, cx);
    drag_over(&harness, "message-facts", cx);
    assert_eq!(
        copied(&harness, cx).trim_end(),
        "Error: The agent quit.\nFolder: ~/api"
    );
}

#[gpui::test]
fn a_drag_from_the_facts_into_the_log_copies_both_without_the_logs_title(cx: &mut TestAppContext) {
    let harness = Harness::with_a_first_message(MESSAGE, cx);
    let from = start_of(place_of(&harness, "message-facts", cx));
    let to = end_of(place_of(&harness, "log-lines", cx));
    drag(&harness, from, to, cx);
    assert_eq!(
        copied(&harness, cx).trim_end(),
        "Error: The agent quit.\nFolder: ~/api\n\nnpm start\nexit 1"
    );
}

#[gpui::test]
fn a_drag_over_the_log_copies_its_lines_as_they_are(cx: &mut TestAppContext) {
    let message = MESSAGE.replace("npm start\n", "npm start\n\n  _at_ index.js\n");
    let harness = Harness::with_a_first_message(&message, cx);
    drag_over(&harness, "log-lines", cx);
    assert_eq!(
        copied(&harness, cx).trim_end(),
        "npm start\n\n  _at_ index.js\nexit 1"
    );
}

#[gpui::test]
fn a_drag_from_the_logs_title_never_copies_the_title(cx: &mut TestAppContext) {
    let harness = Harness::with_a_first_message(MESSAGE, cx);
    let log = place_of(&harness, "message-log", cx);
    let title = point(log.left() + px(40.), log.top() + px(18.));
    let to = end_of(place_of(&harness, "log-lines", cx));
    drag(&harness, title, to, cx);
    assert!(!copied(&harness, cx).contains("Log (last"));
}
