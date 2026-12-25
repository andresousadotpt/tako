use std::time::Duration;

use gpui::{ClipboardItem, TestAppContext, VisualTestContext};
use serde_json::{Value, json};
use tako_protocol::arm::ArmId;
use tako_protocol::error::RpcError;
use tako_protocol::method;
use tako_protocol::repo_or_folder::RepoOrFolder;
use tako_protocol::storage::RepoId;
use tako_protocol::terminal::{CantStartShellData, MAX_TERMINALS};
use tako_protocol::trust::{RepoTrust, TrustState};
use tako_protocol::types::Status;
use tako_testkit::FakeTakod;

use super::trust::{arm_report, detail, trust_report};
use super::{
    API_FOLDER, Harness, api_session, listed_arm, open_api_session_with, ready_agent, session,
    shell_status, type_in_composer,
};

const BUTTON: &str = "open-in-terminal";
const BOX: &str = "terminal-box";
const OPEN: &str = "terminal-box-button";
const OFF: &str = "terminal-box-button-off";
const COMMAND: &str = "attach-command";
const COPY: &str = "copy-attach-command";
const TRUST_PROMPT: &str = "trust-prompt";
const COPIED: &str = "copied-attach-command";

fn prompted_arm(name: &str) -> Value {
    let mut arm = listed_arm(name, "claude-code", false);
    arm["has_agent_session"] = json!(true);
    arm
}

fn arm_in_its_cli(name: &str) -> Value {
    let mut arm = prompted_arm(name);
    arm["state"] = json!("attached");
    arm
}

fn cli_of(name: &str) -> Value {
    json!({
        "terminal": "1",
        "session": "api",
        "folder": "/w/api",
        "arm": name,
        "title": "Claude Code",
        "program": null,
        "exit": null,
    })
}

fn open_with(arms: Vec<Value>, cx: &mut TestAppContext) -> Harness {
    open_api_session_with(arms, vec![ready_agent("claude-code")], cx)
}

fn change(harness: &Harness, arms: Vec<Value>, terminals: &[Value], cx: &mut TestAppContext) {
    harness
        .takod
        .set_reply(method::TERMINAL_LIST, json!({"terminals": terminals}));
    harness
        .takod
        .notify_app(method::SESSION_CHANGED, Some(api_session(arms)));
    harness.takod.notify_app(
        method::TERMINAL_CHANGED,
        Some(json!({"session": "api", "terminals": terminals})),
    );
    cx.run_until_parked();
}

fn press(harness: &Harness, keys: &str, cx: &mut TestAppContext) {
    let window = harness.window(cx);
    cx.simulate_keystrokes(window.into(), keys);
    cx.run_until_parked();
}

fn copied(cx: &mut TestAppContext) -> Option<String> {
    cx.read_from_clipboard().and_then(|item| item.text())
}

fn composer_text(harness: &Harness, cx: &mut TestAppContext) -> String {
    harness
        .window(cx)
        .read_with(cx, |workspace, cx| {
            workspace.session_view().read(cx).composer_text(cx)
        })
        .unwrap()
        .to_string()
}

fn opened_arms(harness: &Harness) -> Vec<Value> {
    let opened = harness.takod.sent(method::TERMINAL_OPEN);
    opened
        .into_iter()
        .map(|params| params["start"]["arm"].clone())
        .collect()
}

fn untrusted_api() -> RepoTrust {
    RepoTrust {
        repo: Some(RepoId("github.com/acme/api".to_string())),
        ..trust_report(TrustState::Untrusted)
    }
}

#[gpui::test]
fn the_box_copies_the_command_of_the_picked_arm(cx: &mut TestAppContext) {
    let harness = open_with(vec![prompted_arm("writer"), prompted_arm("reviewer")], cx);
    press(&harness, "cmd-t", cx);
    assert!(harness.is_on_screen(BOX, cx));
    harness.click(COPY, cx);
    assert_eq!(copied(cx).as_deref(), Some("tako attach api writer"));
    harness.click("open-in-terminal-reviewer", cx);
    harness.click(COPY, cx);
    assert_eq!(copied(cx).as_deref(), Some("tako attach api reviewer"));
    assert!(opened_arms(&harness).is_empty());
}

#[gpui::test]
fn copy_says_copied_for_two_seconds(cx: &mut TestAppContext) {
    let harness = open_with(vec![prompted_arm("writer"), prompted_arm("reviewer")], cx);
    harness.click(BUTTON, cx);
    harness.click(COPY, cx);
    assert!(harness.is_on_screen(COPIED, cx) && !harness.is_on_screen(COPY, cx));
    cx.executor().advance_clock(Duration::from_millis(1500));
    harness.click(COPIED, cx);
    cx.executor().advance_clock(Duration::from_millis(1500));
    cx.run_until_parked();
    assert!(harness.is_on_screen(COPIED, cx));
    cx.executor().advance_clock(Duration::from_millis(600));
    cx.run_until_parked();
    assert!(harness.is_on_screen(COPY, cx) && !harness.is_on_screen(COPIED, cx));

    harness.click(COPY, cx);
    harness.click("open-in-terminal-reviewer", cx);
    assert!(harness.is_on_screen(COPY, cx));
    harness.click(COPY, cx);
    press(&harness, "escape cmd-t", cx);
    assert!(harness.is_on_screen(COPY, cx));
}

#[gpui::test]
fn the_composer_of_an_arm_in_its_cli_keeps_your_text_and_takes_no_changes(cx: &mut TestAppContext) {
    let harness = open_with(vec![prompted_arm("writer")], cx);
    type_in_composer(&harness, "my draft", cx);
    change(&harness, vec![arm_in_its_cli("writer")], &[], cx);
    assert_eq!(composer_text(&harness, cx), "my draft");

    cx.write_to_clipboard(ClipboardItem::new_string("pasted".to_string()));
    type_in_composer(&harness, "typed", cx);
    press(
        &harness,
        "cmd-v backspace cmd-a cmd-x cmd-v enter cmd-enter",
        cx,
    );
    harness.click("send-button", cx);
    assert_eq!(composer_text(&harness, cx), "my draft");
    assert_eq!(copied(cx).as_deref(), Some("pasted"));
    assert_eq!(harness.calls_to(method::ARM_PROMPT), 0);
    press(&harness, "cmd-c", cx);
    assert_eq!(copied(cx).as_deref(), Some("my draft"));

    change(&harness, vec![prompted_arm("writer")], &[], cx);
    press(&harness, "right enter", cx);
    let sent = harness.takod.sent(method::ARM_PROMPT);
    assert_eq!(sent, [json!({"arm": "writer", "prompt": "my draft"})]);
}

#[gpui::test]
fn attach_on_the_card_opens_the_box_with_its_arm(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let harness = open_with(vec![prompted_arm("writer"), prompted_arm("reviewer")], cx);
    cx.write_to_clipboard(ClipboardItem::new_string("mine".to_string()));
    harness.hover("arm-chip-reviewer", cx);
    harness.click("attach-reviewer", cx);
    assert!(harness.is_on_screen(BOX, cx));
    assert!(!harness.is_on_screen("arm-card-reviewer", cx));
    assert_eq!(copied(cx).as_deref(), Some("mine"));
    harness.click(OPEN, cx);
    assert_eq!(opened_arms(&harness), ["reviewer"]);
}

#[gpui::test]
fn opening_an_arm_shows_its_cli_in_the_terminal_tab(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let harness = open_with(vec![prompted_arm("writer")], cx);
    harness.click(BUTTON, cx);
    harness.click(OPEN, cx);
    assert_eq!(opened_arms(&harness), ["writer"]);
    assert!(!harness.is_on_screen(BOX, cx));
    assert!(harness.is_on_screen("terminal-tab", cx));
    assert!(harness.is_on_screen("terminal-item-0", cx));
}

#[gpui::test]
fn the_keys_pick_and_open_an_arm(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let harness = open_with(vec![prompted_arm("writer"), prompted_arm("reviewer")], cx);
    press(&harness, "cmd-t down enter", cx);
    assert_eq!(opened_arms(&harness), ["reviewer"]);
}

#[gpui::test]
fn the_box_closes_on_escape_on_its_button_and_on_a_click_next_to_it(cx: &mut TestAppContext) {
    let harness = open_with(vec![prompted_arm("writer")], cx);
    type_in_composer(&harness, "a", cx);
    press(&harness, "cmd-t escape", cx);
    assert!(!harness.is_on_screen(BOX, cx));
    press(&harness, "b", cx);
    assert_eq!(composer_text(&harness, cx), "ab");

    for next_to_it in [BUTTON, "composer"] {
        harness.click(BUTTON, cx);
        assert!(harness.is_on_screen(BOX, cx));
        harness.click(next_to_it, cx);
        assert!(!harness.is_on_screen(BOX, cx));
    }
    press(&harness, "cmd-t cmd-t", cx);
    assert!(!harness.is_on_screen(BOX, cx));
}

#[gpui::test]
fn a_session_with_no_arm_opens_no_box(cx: &mut TestAppContext) {
    let harness = open_with(vec![], cx);
    harness.click(BUTTON, cx);
    press(&harness, "cmd-t", cx);
    assert!(!harness.is_on_screen(BOX, cx));
}

#[gpui::test]
fn an_arm_that_cant_open_says_why_in_place_of_the_command(cx: &mut TestAppContext) {
    let mut works = prompted_arm("writer");
    works["in_turn"] = json!(true);
    let mut waits = prompted_arm("writer");
    waits["prompt_waits"] = json!(true);
    let mut not_prompted = prompted_arm("writer");
    not_prompted["has_agent_session"] = json!(false);
    let harness = open_with(vec![works], cx);
    harness.click(BUTTON, cx);
    for arm in [waits, not_prompted, arm_in_its_cli("writer")] {
        assert!(harness.is_on_screen("why-it-cant-open", cx));
        assert!(!harness.is_on_screen(COMMAND, cx));
        press(&harness, "enter", cx);
        harness.click(OFF, cx);
        change(&harness, vec![arm], &[], cx);
    }
    assert!(harness.is_on_screen("why-it-cant-open", cx));
    assert!(opened_arms(&harness).is_empty());

    change(&harness, vec![prompted_arm("writer")], &[], cx);
    assert!(!harness.is_on_screen("why-it-cant-open", cx));
    assert!(harness.is_on_screen(COMMAND, cx));
}

#[gpui::test]
fn one_arm_whose_agent_has_no_cli_shows_no_rows(cx: &mut TestAppContext) {
    let mut agent = ready_agent("claude-code");
    agent["attach"] = json!(null);
    let harness = open_api_session_with(vec![prompted_arm("writer")], vec![agent], cx);
    harness.click(BUTTON, cx);
    assert!(harness.is_on_screen("why-it-cant-open", cx));
    assert!(!harness.is_on_screen("open-in-terminal-writer", cx));
}

#[gpui::test]
fn review_opens_the_trust_prompt_of_the_arms_repo(cx: &mut TestAppContext) {
    let takod = FakeTakod::new();
    takod.set_sessions(vec![session("api", API_FOLDER)]);
    takod.set_reply(
        method::SESSION_GET,
        api_session(vec![prompted_arm("writer")]),
    );
    takod.set_reply(
        method::AGENT_LIST,
        json!({"agents": [ready_agent("claude-code")]}),
    );
    takod.set_repo_trust_report(untrusted_api());
    let harness = Harness::start_with(cx, takod, true);
    harness.click("session-api", cx);
    harness.click(BUTTON, cx);
    assert!(!harness.is_on_screen(COMMAND, cx));
    harness.click(OPEN, cx);
    assert!(!harness.is_on_screen(BOX, cx));
    assert!(harness.is_on_screen("trust-prompt", cx));
    assert!(opened_arms(&harness).is_empty());
}

fn review_the_writer(harness: &Harness, cx: &mut TestAppContext) {
    harness.click(BUTTON, cx);
    harness.click("open-in-terminal-writer", cx);
    assert!(harness.is_on_screen("why-it-cant-open", cx));
    assert!(!harness.is_on_screen(COMMAND, cx));
    harness.click(OPEN, cx);
    assert!(!harness.is_on_screen(BOX, cx));
}

#[gpui::test]
fn review_opens_the_question_about_the_arms_worktree(cx: &mut TestAppContext) {
    let harness = open_with(vec![prompted_arm("reader"), prompted_arm("writer")], cx);
    harness.takod.set_repo_trust_report(arm_report("writer"));
    review_the_writer(&harness, cx);
    assert_eq!(
        detail(&harness, cx),
        "Your answer counts only in writer's worktree. Not now keeps the CLI closed."
    );
    change(
        &harness,
        vec![prompted_arm("reader"), prompted_arm("writer")],
        &[],
        cx,
    );
    assert!(harness.is_on_screen(TRUST_PROMPT, cx));
    harness.click("not-now-button", cx);
    assert!(!harness.is_on_screen(TRUST_PROMPT, cx));
    assert!(!harness.is_on_screen("trust-banner", cx));

    review_the_writer(&harness, cx);
    harness.click("trust-button", cx);
    assert!(!harness.is_on_screen(TRUST_PROMPT, cx));
    assert_eq!(harness.takod.trust_writes().len(), 1);
    assert!(harness.takod.sent(method::ARM_START_AGAIN).is_empty());
    assert!(opened_arms(&harness).is_empty());
}

#[gpui::test]
fn a_worktree_that_changed_since_the_box_opened_shows_review(cx: &mut TestAppContext) {
    let harness = open_with(vec![prompted_arm("writer")], cx);
    harness.click(BUTTON, cx);
    harness.takod.set_repo_trust_report(arm_report("writer"));
    harness.takod.fail_with(
        method::TERMINAL_OPEN,
        RpcError::worktree_not_trusted(
            std::path::Path::new(API_FOLDER),
            &ArmId("writer".to_string()),
        ),
    );
    harness.click(OPEN, cx);
    assert!(harness.is_on_screen("why-it-cant-open", cx));
    assert!(!harness.is_on_screen(COMMAND, cx));
}

#[gpui::test]
fn a_repo_that_changed_since_the_box_opened_shows_review(cx: &mut TestAppContext) {
    let harness = open_with(vec![prompted_arm("writer")], cx);
    harness.click(BUTTON, cx);
    harness.takod.set_repo_trust_report(untrusted_api());
    harness.takod.fail_with(
        method::TERMINAL_OPEN,
        RpcError::not_trusted(std::path::Path::new(API_FOLDER), RepoOrFolder::Repo),
    );
    harness.click(OPEN, cx);
    assert!(harness.is_on_screen("why-it-cant-open", cx));
    assert!(!harness.is_on_screen(COMMAND, cx));
}

#[gpui::test]
fn only_the_button_is_off_when_tako_cant_run_a_terminal(cx: &mut TestAppContext) {
    for error in [
        RpcError::too_many_terminals(50),
        RpcError::system_protection_is_off(),
    ] {
        let harness = open_with(vec![prompted_arm("writer")], cx);
        harness.click(BUTTON, cx);
        harness.takod.fail_with(method::TERMINAL_OPEN, error);
        harness.click(OPEN, cx);
        assert!(harness.is_on_screen("why-it-didnt-open", cx));
        assert!(harness.is_on_screen(COMMAND, cx));
        assert!(harness.is_on_screen(OFF, cx));
        assert!(!harness.is_on_screen(OPEN, cx));
    }
}

#[gpui::test]
fn the_box_knows_that_terminals_are_off_before_you_click(cx: &mut TestAppContext) {
    let takod = FakeTakod::new();
    takod.set_sessions(vec![session("api", API_FOLDER)]);
    takod.set_reply(
        method::SESSION_GET,
        api_session(vec![prompted_arm("writer")]),
    );
    takod.fail_with(method::TERMINAL_LIST, RpcError::system_protection_is_off());
    let harness = Harness::start_with(cx, takod, true);
    harness.click("session-api", cx);
    harness.click(BUTTON, cx);
    assert!(harness.is_on_screen("why-it-didnt-open", cx));
    assert!(harness.is_on_screen(OFF, cx));
}

#[gpui::test]
fn the_box_knows_that_50_terminals_are_open_before_you_click(cx: &mut TestAppContext) {
    let harness = open_with(vec![prompted_arm("writer")], cx);
    harness.click(BUTTON, cx);
    assert!(harness.is_on_screen(OPEN, cx));
    let running = shell_status().terminals.remove(0);
    let status = Status {
        terminals: vec![running; MAX_TERMINALS],
        ..Status::default()
    };
    harness
        .takod
        .notify_app(method::STATUS_CHANGED, Some(json!(status)));
    cx.run_until_parked();
    assert!(harness.is_on_screen("why-it-didnt-open", cx));
    assert!(harness.is_on_screen(OFF, cx));
}

#[gpui::test]
fn a_failed_start_offers_another_try_and_an_agent(cx: &mut TestAppContext) {
    let harness = open_with(vec![prompted_arm("writer")], cx);
    harness.takod.fail_with(
        method::TERMINAL_OPEN,
        RpcError::cant_start_shell(CantStartShellData {
            command: "claude".into(),
            reason: "too many open files".to_string(),
        }),
    );
    harness.click(BUTTON, cx);
    harness.click(OPEN, cx);
    harness.click(OPEN, cx);
    assert_eq!(opened_arms(&harness), ["writer", "writer"]);
    harness.click("terminal-box-ask", cx);
    let asked = harness.takod.sent(method::ERROR_ASK).pop().unwrap();
    assert_eq!(
        asked["shown"]["message"],
        "Can't open a terminal: too many open files. writer is back in tako."
    );
    assert_eq!(asked["source"]["session"], "api");
}

#[gpui::test]
fn show_the_terminal_goes_to_the_arms_cli(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let harness = open_with(vec![arm_in_its_cli("writer")], cx);
    harness.hover("arm-chip-writer", cx);
    assert!(!harness.is_on_screen("show-the-terminal-writer", cx));
    change(
        &harness,
        vec![arm_in_its_cli("writer")],
        &[cli_of("writer")],
        cx,
    );
    harness.click("show-the-terminal-writer", cx);
    assert!(harness.is_on_screen("terminal-tab", cx));
    assert!(!harness.is_on_screen("arm-card-writer", cx));

    harness.click("diff-tab", cx);
    harness.click(BUTTON, cx);
    harness.click(OPEN, cx);
    assert!(harness.is_on_screen("terminal-tab", cx));
    assert!(opened_arms(&harness).is_empty());
}

#[gpui::test]
fn closing_a_cli_always_asks(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let harness = open_with(vec![arm_in_its_cli("writer")], cx);
    change(
        &harness,
        vec![arm_in_its_cli("writer")],
        &[cli_of("writer")],
        cx,
    );
    harness.hover("arm-chip-writer", cx);
    harness.click("show-the-terminal-writer", cx);
    harness.click("terminal-cross-0", cx);
    harness.click("keep-open", cx);
    assert_eq!(harness.calls_to(method::TERMINAL_CLOSE), 0);
    harness.click("terminal-cross-0", cx);
    harness.click("close-and-stop", cx);
    assert_eq!(harness.calls_to(method::TERMINAL_CLOSE), 1);
}

#[gpui::test]
fn the_box_fits_the_window(cx: &mut TestAppContext) {
    let harness = open_with(vec![prompted_arm("writer")], cx);
    harness.click(BUTTON, cx);
    assert!(harness.fits_the_window(BOX, cx));
    let mut window = VisualTestContext::from_window(harness.window(cx).into(), cx);
    let (shown, button) = (
        window.debug_bounds(BOX).unwrap(),
        window.debug_bounds(BUTTON).unwrap(),
    );
    assert_eq!(shown.right(), button.right());
    assert!(shown.top() > button.bottom());
}
