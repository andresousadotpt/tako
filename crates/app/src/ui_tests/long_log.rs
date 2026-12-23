use std::ops::RangeInclusive;

use gpui::{
    Bounds, Pixels, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext, point, px, size,
};
use serde_json::json;
use tako_protocol::method;
use tako_testkit::FakeTakod;

use super::{API_FOLDER, Harness, api_session, ready_agent, session};

fn long_message() -> String {
    let log: Vec<String> = (1..=40).map(|line| format!("line {line}")).collect();
    format!(
        "**The arm “codex-1” failed.** Please find the cause and fix it.\n\nError: The agent quit.\n\nLog (last 40 lines):\n```text\n{}\n```\n",
        log.join("\n")
    )
}

fn with_message(text: &str, cx: &mut TestAppContext) -> Harness {
    let takod = FakeTakod::new();
    takod.set_sessions(vec![session("api", API_FOLDER)]);
    takod.set_reply(
        method::AGENT_LIST,
        json!({"agents": [ready_agent("claude-code")]}),
    );
    let mut asked = api_session(Vec::new());
    asked["first_message"] = json!({"text": text, "removed": 0});
    takod.set_reply(method::SESSION_GET, asked);
    let harness = Harness::start_with(cx, takod, true);
    harness.click("session-api", cx);
    harness
}

fn visual(harness: &Harness, cx: &mut TestAppContext) -> VisualTestContext {
    VisualTestContext::from_window(harness.window(cx).into(), cx)
}

fn bounds(harness: &Harness, selector: &'static str, cx: &mut TestAppContext) -> Bounds<Pixels> {
    visual(harness, cx)
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("nothing on screen is named {selector}"))
}

fn resize(harness: &Harness, height: f32, cx: &mut TestAppContext) {
    visual(harness, cx).simulate_resize(size(px(1200.), px(height)));
    cx.run_until_parked();
}

fn scroll(harness: &Harness, distance: f32, cx: &mut TestAppContext) {
    let position = bounds(harness, "log-lines", cx).center();
    visual(harness, cx).simulate_event(ScrollEvent {
        position,
        delta: ScrollDelta::Pixels(point(px(0.), px(distance))),
        ..ScrollEvent::default()
    });
    cx.run_until_parked();
}

fn lines_in_view(harness: &Harness, cx: &mut TestAppContext) -> RangeInclusive<usize> {
    harness
        .window(cx)
        .read_with(cx, |workspace, cx| {
            workspace
                .session_view()
                .read(cx)
                .message_card_state()
                .log
                .in_view()
        })
        .unwrap()
        .expect("no log line is in view")
}

fn assert_you_can_send(harness: &Harness, height: f32, cx: &mut TestAppContext) {
    for control in ["composer-input", "send-button"] {
        let bottom = bounds(harness, control, cx).bottom();
        assert!(
            bottom <= px(height),
            "{control} ends at {bottom} in a window of {height}"
        );
    }
}

#[gpui::test]
fn a_long_log_starts_folded_to_its_last_lines(cx: &mut TestAppContext) {
    let harness = with_message(&long_message(), cx);
    assert!(harness.is_on_screen("fold-log", cx));
    assert!(harness.is_on_screen("earlier-lines", cx));
    assert!(!harness.is_on_screen("log-scroll-track", cx));
    assert_eq!(bounds(&harness, "log-lines", cx).size.height, px(120.));
}

#[gpui::test]
fn a_log_of_six_lines_does_not_fold(cx: &mut TestAppContext) {
    let harness = with_message(
        "**It failed.**\n\nError: no\n\nLog (last 6 lines):\n```text\n1\n2\n3\n4\n5\n6\n```\n",
        cx,
    );
    assert!(harness.is_on_screen("message-log", cx));
    assert!(!harness.is_on_screen("fold-log", cx));
    assert!(!harness.is_on_screen("earlier-lines", cx));
}

#[gpui::test]
fn an_open_log_starts_at_its_end_and_folds_again(cx: &mut TestAppContext) {
    let harness = with_message(&long_message(), cx);
    harness.click("fold-log", cx);
    assert!(harness.is_on_screen("log-scroll-track", cx));
    assert!(!harness.is_on_screen("earlier-lines", cx));
    assert_eq!(*lines_in_view(&harness, cx).end(), 40);
    assert!(lines_in_view(&harness, cx).count() > 6);

    harness.click("fold-log", cx);
    assert!(harness.is_on_screen("earlier-lines", cx));
    assert!(!harness.is_on_screen("log-scroll-track", cx));
}

#[gpui::test]
fn an_open_log_scrolls_by_whole_lines(cx: &mut TestAppContext) {
    let harness = with_message(&long_message(), cx);
    harness.click("fold-log", cx);
    let at_the_end = lines_in_view(&harness, cx);
    let headline = bounds(&harness, "message-facts", cx);

    scroll(&harness, 15., cx);
    assert_eq!(lines_in_view(&harness, cx), at_the_end);
    scroll(&harness, 15., cx);
    let one_up = at_the_end.start() - 1..=at_the_end.end() - 1;
    assert_eq!(lines_in_view(&harness, cx), one_up);
    scroll(&harness, 5000., cx);
    assert_eq!(*lines_in_view(&harness, cx).start(), 1);
    assert_eq!(bounds(&harness, "message-facts", cx), headline);
}

#[gpui::test]
fn the_notes_and_send_stay_in_view_in_every_window(cx: &mut TestAppContext) {
    let harness = with_message(&long_message(), cx);
    for height in [900., 700., 560., 460.] {
        resize(&harness, height, cx);
        assert_you_can_send(&harness, height, cx);
        harness.click("fold-log", cx);
        assert_you_can_send(&harness, height, cx);
        assert_eq!(*lines_in_view(&harness, cx).end(), 40);
        harness.click("fold-log", cx);
    }
}

#[gpui::test]
fn the_notes_and_send_stay_in_view_under_a_long_error(cx: &mut TestAppContext) {
    let error = "the agent said a lot ".repeat(400);
    let message = long_message().replace("The agent quit.", &error);
    let harness = with_message(&message, cx);
    resize(&harness, 700., cx);
    assert_you_can_send(&harness, 700., cx);
}

#[gpui::test]
fn the_notes_and_send_stay_in_view_under_a_line_that_wraps(cx: &mut TestAppContext) {
    let wide = "a very wide line ".repeat(400);
    let harness = with_message(&long_message().replace("line 38", &wide), cx);
    resize(&harness, 700., cx);
    assert_you_can_send(&harness, 700., cx);
    harness.click("fold-log", cx);
    assert_you_can_send(&harness, 700., cx);
    assert_eq!(lines_in_view(&harness, cx), 38..=40);
}

#[gpui::test]
fn a_line_that_wraps_counts_once_when_you_scroll(cx: &mut TestAppContext) {
    let wide = "a very wide line ".repeat(20);
    let harness = with_message(&long_message().replace("line 38", &wide), cx);
    resize(&harness, 560., cx);
    harness.click("fold-log", cx);
    let at_the_end = lines_in_view(&harness, cx);
    assert_eq!(*at_the_end.end(), 40);
    scroll(&harness, 40., cx);
    assert_eq!(*lines_in_view(&harness, cx).end(), 38);
}

#[gpui::test]
fn an_open_log_with_room_shows_every_line_and_no_scroll_bar(cx: &mut TestAppContext) {
    let harness = with_message(&long_message(), cx);
    resize(&harness, 1600., cx);
    harness.click("fold-log", cx);
    assert_eq!(lines_in_view(&harness, cx), 1..=40);
    assert!(!harness.is_on_screen("log-scroll-track", cx));
}

#[gpui::test]
fn the_agent_gets_the_whole_log_folded_or_not(cx: &mut TestAppContext) {
    for opens in [false, true] {
        let harness = with_message(&long_message(), cx);
        if opens {
            harness.click("fold-log", cx);
        }
        let window = harness.window(cx);
        cx.simulate_input(window.into(), "I upgraded Node.");
        cx.simulate_keystrokes(window.into(), "enter");
        cx.run_until_parked();
        let sent = harness.takod.sent(method::ARM_START);
        let prompt = format!("{}\n\nI upgraded Node.", long_message().trim_end());
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0]["prompt"], json!(prompt));
        window
            .update(cx, |_, window, _| window.remove_window())
            .unwrap();
        cx.run_until_parked();
    }
}
