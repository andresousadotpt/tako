use gpui::{KeyUpEvent, Keystroke, TestAppContext, VisualTestContext};
use serde_json::{Value, json};
use tako_protocol::method;

use super::{
    Harness, ask, asked_to_run, claude_options, listed_arm, open_api_session, type_in_composer,
};

pub(super) fn press(harness: &Harness, keys: &'static str, cx: &mut TestAppContext) {
    let window = harness.window(cx);
    for key in keys.split(' ') {
        cx.simulate_keystrokes(window.into(), key);
        let keystroke = Keystroke::parse(key).unwrap();
        let mut window = VisualTestContext::from_window(window.into(), cx);
        window.simulate_event(KeyUpEvent { keystroke });
        cx.run_until_parked();
    }
}

pub(super) fn opens_and_closes(
    harness: &Harness,
    button: &'static str,
    menu: &'static str,
    cx: &mut TestAppContext,
) {
    for is_open in [true, false, true, false] {
        harness.click(button, cx);
        assert_eq!(harness.is_on_screen(menu, cx), is_open, "{button}");
    }
}

pub(super) fn closes_with_the_keyboard(
    harness: &Harness,
    button: &'static str,
    menu: &'static str,
    tabs_back_to_the_button: usize,
    cx: &mut TestAppContext,
) {
    for key in ["enter", "space"] {
        harness.click(button, cx);
        for _ in 0..tabs_back_to_the_button {
            press(harness, "tab", cx);
        }
        assert!(harness.is_on_screen(menu, cx), "{button}");
        press(harness, key, cx);
        assert!(!harness.is_on_screen(menu, cx), "{button}: {key}");
    }
}

fn type_text(harness: &Harness, text: &str, cx: &mut TestAppContext) {
    let window = harness.window(cx);
    cx.simulate_input(window.into(), text);
    cx.run_until_parked();
}

fn composer_text(harness: &Harness, cx: &mut TestAppContext) -> String {
    let window = harness.window(cx);
    window
        .read_with(cx, |workspace, cx| {
            workspace.session_view().read(cx).composer_text(cx)
        })
        .unwrap()
}

fn answers(harness: &Harness) -> Vec<String> {
    let sent = harness.takod.sent(method::PERMISSION_ANSWER);
    let option = |answer: &Value| answer["option"].as_str().unwrap().to_string();
    sent.iter().map(option).collect()
}

fn typing_when_an_arm_asks(options: Value, cx: &mut TestAppContext) -> Harness {
    let harness = open_api_session(vec![listed_arm("codex-1", "codex", true)], cx);
    harness.click("composer-input", cx);
    ask(&harness, asked_to_run("p1", "codex-1", options), cx);
    harness
}

#[gpui::test]
fn tab_from_an_empty_message_box_goes_to_allow_once(cx: &mut TestAppContext) {
    let harness = typing_when_an_arm_asks(claude_options(), cx);
    press(&harness, "tab enter", cx);
    assert_eq!(answers(&harness), ["allow"]);
}

#[gpui::test]
fn tab_goes_through_the_answers_and_shift_tab_goes_back(cx: &mut TestAppContext) {
    let harness = typing_when_an_arm_asks(claude_options(), cx);
    press(&harness, "tab tab tab space", cx);
    assert_eq!(answers(&harness), ["reject"]);

    let harness = typing_when_an_arm_asks(claude_options(), cx);
    press(&harness, "tab tab tab shift-tab shift-tab space", cx);
    assert_eq!(answers(&harness), ["allow"]);
}

#[gpui::test]
fn tab_skips_a_gray_button(cx: &mut TestAppContext) {
    let only_deny = json!([{"optionId": "reject", "name": "Reject", "kind": "reject_once"}]);
    let harness = typing_when_an_arm_asks(only_deny, cx);
    press(&harness, "tab enter", cx);
    assert_eq!(answers(&harness), ["reject"]);
}

#[gpui::test]
fn you_go_on_typing_after_an_answer_with_the_keyboard(cx: &mut TestAppContext) {
    let harness = typing_when_an_arm_asks(claude_options(), cx);
    press(&harness, "tab enter", cx);
    type_text(&harness, "next", cx);
    assert_eq!(composer_text(&harness, cx), "next");
}

#[gpui::test]
fn a_prompt_never_takes_the_focus_while_you_type(cx: &mut TestAppContext) {
    let harness = typing_when_an_arm_asks(claude_options(), cx);
    type_text(&harness, "a b", cx);
    press(&harness, "space tab space", cx);
    assert_eq!(answers(&harness), Vec::<String>::new());
    assert!(composer_text(&harness, cx).starts_with("a b"));
}

#[gpui::test]
fn a_click_on_a_button_leaves_the_focus_in_your_text(cx: &mut TestAppContext) {
    let harness = open_api_session(vec![listed_arm("codex-1", "codex", true)], cx);
    ask(
        &harness,
        asked_to_run("p1", "codex-1", claude_options()),
        cx,
    );
    type_in_composer(&harness, "one", cx);
    harness.click("allow-once-p1", cx);
    type_text(&harness, " two", cx);
    assert_eq!(answers(&harness), ["allow"]);
    assert_eq!(composer_text(&harness, cx), "one two");
}
