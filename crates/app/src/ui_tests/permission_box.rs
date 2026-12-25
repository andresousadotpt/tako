use gpui::{
    Bounds, Pixels, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext, point, px, size,
};
use serde_json::{Value, json};
use tako_protocol::permission::PermissionId;
use tako_protocol::{RpcError, method};

use super::{Harness, ask, asked_to_run, claude_options, close, listed_arm, open_api_session};
use crate::permission_prompt::subject_box::{Drawn, SubjectBox, TALLEST};

const LINE: f32 = 18.;

fn command_of(lines: usize) -> String {
    let lines: Vec<String> = (1..=lines).map(|line| format!("echo {line}")).collect();
    lines.join("\n")
}

fn to_run(permission: &str, command: &str) -> Value {
    let mut asked = asked_to_run(permission, "codex-1", claude_options());
    asked["tool_call"]["rawInput"]["command"] = json!(command);
    asked
}

fn to_delete(files: usize) -> Value {
    let mut asked = asked_to_run("p1", "codex-1", claude_options());
    let paths = (1..=files).map(|file| json!({"path": format!("/work/{file}.sql")}));
    asked["tool_call"] = json!({
        "toolCallId": "call-1",
        "kind": "delete",
        "locations": paths.collect::<Vec<Value>>(),
    });
    let rules = (1..=files).map(|file| json!(format!("edit(/work/{file}.sql)")));
    asked["suggested"] = rules.collect();
    asked
}

fn with_prompt(asked: Value, cx: &mut TestAppContext) -> Harness {
    let harness = open_api_session(vec![listed_arm("codex-1", "codex", true)], cx);
    ask(&harness, asked, cx);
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

fn press(harness: &Harness, keys: &str, cx: &mut TestAppContext) {
    let window = harness.window(cx);
    cx.simulate_keystrokes(window.into(), keys);
    cx.run_until_parked();
}

fn in_the_box<T>(
    harness: &Harness,
    permission: &str,
    cx: &mut TestAppContext,
    read: impl FnOnce(&SubjectBox) -> T,
) -> T {
    harness
        .window(cx)
        .read_with(cx, |workspace, cx| {
            read(workspace.session_view().read(cx).prompt_box(permission))
        })
        .unwrap()
}

fn drawn(harness: &Harness, cx: &mut TestAppContext) -> Drawn {
    in_the_box(harness, "p1", cx, |subject_box| subject_box.drawn())
}

fn scrolled(harness: &Harness, cx: &mut TestAppContext) -> Pixels {
    in_the_box(harness, "p1", cx, |subject_box| subject_box.scrolled())
}

fn assert_in_view(
    harness: &Harness,
    controls: &[&'static str],
    height: f32,
    cx: &mut TestAppContext,
) {
    for control in controls {
        let bottom = bounds(harness, control, cx).bottom();
        assert!(
            bottom <= px(height),
            "{control} ends at {bottom} in a window of {height}"
        );
    }
}

const ANSWERS: [&str; 4] = ["allow-once-p1", "deny-p1", "composer-input", "send-button"];

#[gpui::test]
fn a_box_grows_to_eight_lines_and_then_scrolls(cx: &mut TestAppContext) {
    for (lines, height, scrolls) in [
        (1, px(34.), false),
        (3, px(70.), false),
        (8, px(160.), false),
        (9, TALLEST, true),
        (23, TALLEST, true),
    ] {
        let harness = with_prompt(to_run("p1", &command_of(lines)), cx);
        assert_eq!(
            bounds(&harness, "prompt-box-p1", cx).size.height,
            height,
            "{lines}"
        );
        assert_eq!(drawn(&harness, cx), Drawn { lines, scrolls });
        assert_eq!(harness.is_on_screen("prompt-scroll-note-p1", cx), scrolls);
        let window = harness.window(cx);
        window
            .update(cx, |_, window, _| window.remove_window())
            .unwrap();
        cx.run_until_parked();
    }
}

#[gpui::test]
fn a_line_that_wraps_counts_as_the_lines_it_takes(cx: &mut TestAppContext) {
    let harness = with_prompt(to_run("p1", &"a very long command ".repeat(200)), cx);
    let drawn = drawn(&harness, cx);
    assert!(drawn.scrolls);
    assert!(drawn.lines > 8, "{drawn:?}");
    assert_eq!(bounds(&harness, "prompt-box-p1", cx).size.height, TALLEST);
}

#[gpui::test]
fn the_buttons_stay_in_view_with_hundreds_of_files(cx: &mut TestAppContext) {
    let harness = with_prompt(to_delete(400), cx);
    for height in [900., 700., 560., 460., 380.] {
        resize(&harness, height, cx);
        assert_in_view(&harness, &ANSWERS, height, cx);
        let shown = bounds(&harness, "prompt-box-p1", cx).size.height;
        assert!(shown >= px(LINE * 2.), "{shown} in a window of {height}");
        let title = bounds(&harness, "prompt-title-p1", cx).size.height;
        assert_eq!(title, px(16.));
    }
    resize(&harness, 200., cx);
    let shown = bounds(&harness, "prompt-box-p1", cx).size.height;
    assert_eq!(shown, px(LINE * 2. + 16.));
}

#[gpui::test]
fn a_short_box_keeps_its_height_in_a_small_window(cx: &mut TestAppContext) {
    let harness = with_prompt(to_run("p1", "pnpm test"), cx);
    resize(&harness, 380., cx);
    assert_eq!(bounds(&harness, "prompt-box-p1", cx).size.height, px(34.));
    assert_in_view(&harness, &ANSWERS, 380., cx);
}

#[gpui::test]
fn the_rule_editor_keeps_its_buttons_in_view(cx: &mut TestAppContext) {
    let harness = with_prompt(to_delete(14), cx);
    harness.click("always-allow-p1", cx);
    for height in [900., 700., 560., 480.] {
        resize(&harness, height, cx);
        let controls = ["add-and-allow-p1", "cancel-rules-p1", "send-button"];
        assert_in_view(&harness, &controls, height, cx);
        let rules = bounds(&harness, "rule-fields-p1", cx);
        let buttons = bounds(&harness, "add-and-allow-p1", cx);
        assert!(rules.bottom() < buttons.top());
        assert!(rules.size.height >= px(30.));
        assert!(rules.size.height <= TALLEST);
    }
}

#[gpui::test]
fn a_rule_with_an_error_scrolls_into_view(cx: &mut TestAppContext) {
    let harness = with_prompt(to_delete(14), cx);
    harness.click("always-allow-p1", cx);
    harness
        .window(cx)
        .update(cx, |workspace, window, cx| {
            let view = workspace.session_view().clone();
            let editor = view
                .read(cx)
                .rule_editor(&PermissionId("p1".to_string()))
                .unwrap();
            let input = editor.fields[11].input.clone();
            input.update(cx, |input, cx| input.set_value("", window, cx));
        })
        .unwrap();
    harness.click("add-and-allow-p1", cx);
    let error = bounds(&harness, "rule-error-p1-11", cx);
    let rules = bounds(&harness, "rule-fields-p1", cx);
    assert!(
        error.top() >= rules.top() && error.bottom() <= rules.bottom(),
        "{error:?} {rules:?}"
    );
}

#[gpui::test]
fn the_box_scrolls_with_the_keyboard(cx: &mut TestAppContext) {
    let harness = with_prompt(to_run("p1", &command_of(23)), cx);
    let to_the_end = px(23. * LINE + 14.) - (TALLEST - px(2.));
    harness.click("composer-input", cx);
    press(&harness, "shift-tab shift-tab shift-tab shift-tab", cx);
    for (key, from_the_top) in [
        ("down", px(LINE)),
        ("up", px(0.)),
        ("up", px(0.)),
        ("pagedown", TALLEST - px(2. + LINE)),
        ("pageup", px(0.)),
        ("end", to_the_end),
        ("down", to_the_end),
        ("home", px(0.)),
    ] {
        press(&harness, key, cx);
        assert_eq!(scrolled(&harness, cx), from_the_top, "{key}");
    }
    press(&harness, "tab", cx);
    press(&harness, "down", cx);
    assert_eq!(scrolled(&harness, cx), px(0.));
}

#[gpui::test]
fn the_box_keeps_its_place_until_the_prompt_closes(cx: &mut TestAppContext) {
    let harness = with_prompt(to_run("p1", &command_of(23)), cx);
    let position = bounds(&harness, "prompt-box-p1", cx).center();
    visual(&harness, cx).simulate_event(ScrollEvent {
        position,
        delta: ScrollDelta::Pixels(point(px(0.), px(-50.))),
        ..ScrollEvent::default()
    });
    cx.run_until_parked();
    assert_eq!(scrolled(&harness, cx), px(50.));

    harness.takod.fail_with(
        method::PERMISSION_ANSWER,
        RpcError::internal("try again".to_string()),
    );
    harness.click("allow-once-p1", cx);
    assert_eq!(scrolled(&harness, cx), px(50.));

    close(&harness, "p1", cx);
    ask(&harness, to_run("p1", &command_of(23)), cx);
    assert_eq!(scrolled(&harness, cx), px(0.));
}

#[gpui::test]
fn two_prompts_scroll_on_their_own(cx: &mut TestAppContext) {
    let harness = with_prompt(to_run("p1", &command_of(23)), cx);
    ask(&harness, to_run("p2", &command_of(30)), cx);
    let position = bounds(&harness, "prompt-box-p1", cx).center();
    visual(&harness, cx).simulate_event(ScrollEvent {
        position,
        delta: ScrollDelta::Pixels(point(px(0.), px(-50.))),
        ..ScrollEvent::default()
    });
    cx.run_until_parked();
    assert_eq!(scrolled(&harness, cx), px(50.));
    let second = in_the_box(&harness, "p2", cx, |subject_box| subject_box.scrolled());
    assert_eq!(second, px(0.));
    resize(&harness, 700., cx);
    assert_in_view(&harness, &["deny-p1", "deny-p2", "send-button"], 700., cx);
}
