use gpui::{TestAppContext, VisualTestContext};
use serde_json::{Value, json};
use tako_protocol::trust::TrustState;
use tako_protocol::{RpcError, method};
use tako_testkit::FakeTakod;

use super::buttons::{closes_with_the_keyboard, opens_and_closes, press};
use super::trust::trust_report;
use super::{Harness, session};

const API: &str = "/Users/example/repos/api";
const WEB: &str = "/Users/example/repos/web";

fn arm(name: &str, place: Value, replaces: Option<&str>) -> Value {
    json!({"name": name, "place": place, "content": {"arm": {
        "shown_name": null, "tools": ["read"], "model": null, "replaces": replaces,
        "stage": null, "changes": [], "writes_plan": false,
    }}})
}

fn in_api(name: &str) -> Value {
    json!({
        "source": "repo", "folder": API,
        "path": format!("{API}/.tako/arms/{name}.yaml"),
    })
}

fn broken() -> Value {
    json!({"name": "rollback-check", "place": in_api("rollback-check"), "content": {"error": {
        "path": format!("{API}/.tako/arms/rollback-check.yaml"),
        "line": 3, "column": null, "message": "\"tool\" isn't a field of an arm.",
    }}})
}

fn feature() -> Value {
    json!({"name": "feature", "place": {"source": "shipped"}, "content": {"loop": {
        "shown_name": "Feature", "intent": "feature", "learning": "auto", "model": null,
        "entries": [
            {"kind": "stage", "name": "write", "arms": ["writer"], "runs": "once", "model": null, "on_fail": null},
            {"kind": "plan_gate"},
        ],
    }}})
}

fn list(off: Value) -> Value {
    json!({"files": [
        arm("writer", json!({"source": "shipped"}), None),
        arm("reviewer", json!({"source": "shipped"}), None),
        arm("rust-reviewer", in_api("rust-reviewer"), Some("reviewer")),
        broken(),
    ], "off": off, "not_trusted": []})
}

fn not_trusted() -> Value {
    json!({
        "files": [arm("writer", json!({"source": "shipped"}), None)],
        "off": [],
        "not_trusted": [API],
    })
}

fn open_a_repo_you_dont_trust(cx: &mut TestAppContext) -> Harness {
    let harness = start(cx);
    harness
        .takod
        .set_reply(method::ARM_FILE_LIST, not_trusted());
    harness
        .takod
        .set_repo_trust_report(trust_report(TrustState::Untrusted));
    harness.click("session-s1", cx);
    harness.click("page-arms-and-loops", cx);
    harness
}

fn start(cx: &mut TestAppContext) -> Harness {
    let takod = FakeTakod::new();
    takod.set_sessions(vec![session("s1", API)]);
    takod.set_reply(
        method::REPO_LIST,
        json!({
            "repos": [
                {"repo": "github.com/acme/web", "folders": [WEB]},
                {"repo": "github.com/acme/api", "folders": [API]},
            ],
            "last_used": {API: 1, WEB: 2},
        }),
    );
    takod.set_reply(method::ARM_FILE_LIST, list(json!([])));
    takod.set_reply(method::LOOP_LIST, json!({"files": [feature()]}));
    Harness::start_with(cx, takod, true)
}

fn open_from_the_session(cx: &mut TestAppContext) -> Harness {
    let harness = start(cx);
    harness.click("session-s1", cx);
    harness.click("page-arms-and-loops", cx);
    harness
}

fn last(harness: &Harness, method: &str) -> Value {
    harness.takod.sent(method).pop().unwrap()
}

fn type_text(harness: &Harness, text: &str, cx: &mut TestAppContext) {
    let mut window = VisualTestContext::from_window(harness.window(cx).into(), cx);
    window.simulate_input(text);
    cx.run_until_parked();
}

#[gpui::test]
fn the_page_shows_the_arms_of_the_repo_you_came_from(cx: &mut TestAppContext) {
    let harness = open_from_the_session(cx);
    assert_eq!(
        last(&harness, method::ARM_FILE_LIST),
        json!({"folders": [API], "session": "s1"})
    );
    for arm in ["arm-writer", "arm-reviewer", "arm-rust-reviewer"] {
        assert!(harness.is_on_screen(arm, cx), "{arm}");
    }
    assert!(harness.is_on_screen("broken-rollback-check", cx));
}

#[gpui::test]
fn with_no_session_the_page_shows_the_repo_you_used_last(cx: &mut TestAppContext) {
    let harness = start(cx);
    harness.click("page-arms-and-loops", cx);
    assert_eq!(
        last(&harness, method::ARM_FILE_LIST),
        json!({"folders": [WEB], "session": null})
    );
    assert!(harness.is_on_screen("arm-writer", cx));
    assert!(!harness.is_on_screen("arm-rust-reviewer", cx));
}

#[gpui::test]
fn show_picks_global_arms_every_repo_or_another_repo(cx: &mut TestAppContext) {
    let harness = open_from_the_session(cx);
    harness.click("show-global", cx);
    assert_eq!(last(&harness, method::ARM_FILE_LIST)["folders"], json!([]));
    assert!(!harness.is_on_screen("arm-rust-reviewer", cx));
    harness.click("show-all", cx);
    assert_eq!(
        last(&harness, method::ARM_FILE_LIST)["folders"],
        json!([WEB, API])
    );
    assert!(harness.is_on_screen("arm-rust-reviewer", cx));
    harness.click("show-this-repo", cx);
    harness.click("show-this-repo", cx);
    harness.click("choice-web", cx);
    assert_eq!(
        last(&harness, method::ARM_FILE_LIST)["folders"],
        json!([WEB])
    );
}

#[gpui::test]
fn you_turn_an_arm_off_for_the_session_the_repo_or_everywhere(cx: &mut TestAppContext) {
    let harness = open_from_the_session(cx);
    let places = [
        (
            "choice-For this session",
            json!({"in": "session", "session": "s1"}),
        ),
        ("choice-In api", json!({"in": "repo", "folder": API})),
        ("choice-Everywhere", json!({"in": "you"})),
    ];
    for (choice, place) in places {
        harness.click("turn-writer-off", cx);
        harness.click(choice, cx);
        assert_eq!(
            last(&harness, method::ARM_FILE_SET_OFF),
            json!({"name": "writer", "is_off": true, "place": place})
        );
    }
}

#[gpui::test]
fn an_arm_that_is_off_turns_on_from_the_same_menu(cx: &mut TestAppContext) {
    let harness = open_from_the_session(cx);
    let off = json!([{"name": "writer", "place": {"in": "you"}}]);
    harness.takod.set_reply(method::ARM_FILE_LIST, list(off));
    harness.takod.notify_app(method::ARM_FILE_CHANGED, None);
    cx.run_until_parked();
    harness.click("turn-writer-on", cx);
    harness.click("choice-Everywhere", cx);
    assert_eq!(
        last(&harness, method::ARM_FILE_SET_OFF),
        json!({"name": "writer", "is_off": false, "place": {"in": "you"}})
    );
}

#[gpui::test]
fn a_refused_change_says_why_under_the_arm(cx: &mut TestAppContext) {
    let harness = open_from_the_session(cx);
    harness.takod.fail_with(
        method::ARM_FILE_SET_OFF,
        RpcError::internal("No space left on device"),
    );
    harness.click("turn-writer-off", cx);
    harness.click("choice-Everywhere", cx);
    assert!(harness.is_on_screen("cant-turn-the-arm", cx));
}

#[gpui::test]
fn escape_closes_the_menu_and_changes_nothing(cx: &mut TestAppContext) {
    let harness = open_from_the_session(cx);
    harness.click("turn-writer-off", cx);
    assert!(harness.is_on_screen("choice-menu", cx));
    press(&harness, "escape", cx);
    assert!(!harness.is_on_screen("choice-menu", cx));
    assert_eq!(harness.calls_to(method::ARM_FILE_SET_OFF), 0);
}

#[gpui::test]
fn the_search_keeps_the_arms_whose_name_matches(cx: &mut TestAppContext) {
    let harness = open_from_the_session(cx);
    harness.click("search-arms", cx);
    type_text(&harness, "rust", cx);
    assert!(harness.is_on_screen("arm-rust-reviewer", cx));
    assert!(!harness.is_on_screen("arm-writer", cx));
    type_text(&harness, " sql", cx);
    assert!(harness.is_on_screen("no-arm-matches", cx));
}

#[gpui::test]
fn the_loops_tab_lists_the_loops(cx: &mut TestAppContext) {
    let harness = open_from_the_session(cx);
    harness.click("loops-tab", cx);
    assert!(harness.is_on_screen("loop-feature", cx));
    assert!(!harness.is_on_screen("arm-writer", cx));
}

#[gpui::test]
fn a_file_you_save_shows_without_a_restart(cx: &mut TestAppContext) {
    let harness = open_from_the_session(cx);
    let before = harness.calls_to(method::ARM_FILE_LIST);
    harness.takod.notify_app(method::LOOP_CHANGED, None);
    cx.run_until_parked();
    assert_eq!(harness.calls_to(method::ARM_FILE_LIST), before + 1);
    harness
        .takod
        .notify_app(method::REPO_TRUST_CHANGED, Some(json!({"folder": API})));
    cx.run_until_parked();
    assert_eq!(harness.calls_to(method::ARM_FILE_LIST), before + 2);
    harness.click("page-notes", cx);
    harness.takod.notify_app(method::ARM_FILE_CHANGED, None);
    cx.run_until_parked();
    assert_eq!(harness.calls_to(method::ARM_FILE_LIST), before + 2);
}

#[gpui::test]
fn ask_an_agent_sends_the_file_that_tako_cant_use(cx: &mut TestAppContext) {
    let harness = open_from_the_session(cx);
    harness.click("ask-about-rollback-check", cx);
    let asked = last(&harness, method::ERROR_ASK);
    assert_eq!(
        asked["source"],
        json!({"kind": "file", "path": format!("{API}/.tako/arms/rollback-check.yaml")})
    );
    assert_eq!(
        asked["shown"]["output"],
        "Line 3: \"tool\" isn't a field of an arm."
    );
}

#[gpui::test]
fn a_repo_you_dont_trust_says_so_on_both_tabs_and_in_its_group(cx: &mut TestAppContext) {
    let harness = open_a_repo_you_dont_trust(cx);
    assert!(harness.is_on_screen("repo-not-trusted", cx));
    assert!(harness.is_on_screen("arm-writer", cx));

    harness.click("loops-tab", cx);
    assert!(harness.is_on_screen("repo-not-trusted", cx));

    harness.click("arms-tab", cx);
    harness.click("show-all", cx);
    assert!(harness.is_on_screen("repo-not-trusted", cx));

    harness.click("show-global", cx);
    assert!(!harness.is_on_screen("repo-not-trusted", cx));
}

#[gpui::test]
fn review_opens_the_question_in_a_session_of_the_repo(cx: &mut TestAppContext) {
    let harness = open_a_repo_you_dont_trust(cx);
    harness.click("review-the-repo", cx);
    assert!(!harness.is_on_screen("arms-page", cx));
    assert!(harness.is_on_screen("trust-prompt", cx));
}

#[gpui::test]
fn a_new_file_cant_go_into_a_repo_you_dont_trust(cx: &mut TestAppContext) {
    let harness = open_a_repo_you_dont_trust(cx);
    harness.click("new-definition", cx);
    type_text(&harness, "rollback-check", cx);
    harness.click("new-file-repo", cx);
    harness.takod.set_reply(
        method::DEFINITION_CREATE,
        json!({"path": "/Users/example/.tako/arms/rollback-check.yaml"}),
    );
    harness.click("create-new-file", cx);
    assert_eq!(
        last(&harness, method::DEFINITION_CREATE)["place"],
        json!({"in": "you"})
    );
}

fn opened(cx: &TestAppContext) -> Option<String> {
    cx.opened_path().map(|path| path.display().to_string())
}

#[gpui::test]
fn a_new_arm_is_created_in_the_place_you_pick_and_its_file_opens(cx: &mut TestAppContext) {
    let harness = open_from_the_session(cx);
    harness.click("new-definition", cx);
    press(&harness, "enter", cx);
    assert_eq!(harness.calls_to(method::DEFINITION_CREATE), 0);
    type_text(&harness, "rollback-check", cx);
    harness.click("new-file-repo", cx);
    harness.click("create-new-file", cx);
    assert_eq!(
        last(&harness, method::DEFINITION_CREATE),
        json!({
            "kind": "arm", "name": "rollback-check", "copy_of": null,
            "place": {"in": "repo", "folder": API},
        })
    );
    assert!(!harness.is_on_screen("new-file", cx));
    assert_eq!(
        opened(cx).as_deref(),
        Some("/Users/example/.tako/arms/rollback-check.md")
    );
}

#[gpui::test]
fn a_refused_name_stays_in_the_form_with_the_reason(cx: &mut TestAppContext) {
    let harness = open_from_the_session(cx);
    harness.takod.fail_with(
        method::DEFINITION_CREATE,
        RpcError::definition_taken("mine", "/Users/example/.tako/arms/mine.md".into()),
    );
    harness.click("new-definition", cx);
    type_text(&harness, "mine", cx);
    press(&harness, "enter", cx);
    assert!(harness.is_on_screen("cant-create-the-file", cx));
    assert_eq!(opened(cx), None);
    type_text(&harness, "2", cx);
    assert!(!harness.is_on_screen("cant-create-the-file", cx));
    press(&harness, "escape", cx);
    assert!(!harness.is_on_screen("new-file", cx));
}

#[gpui::test]
fn a_new_loop_copies_the_stages_of_the_loop_you_pick(cx: &mut TestAppContext) {
    let harness = open_from_the_session(cx);
    harness.click("loops-tab", cx);
    harness.click("new-definition", cx);
    type_text(&harness, "careful", cx);
    harness.click("loop-to-copy", cx);
    assert!(harness.is_on_screen("choice-menu", cx));
    press(&harness, "escape", cx);
    assert!(!harness.is_on_screen("choice-menu", cx));
    assert!(harness.is_on_screen("new-file", cx));
    harness.click("loop-to-copy", cx);
    harness.click("choice-Feature", cx);
    harness.click("create-new-file", cx);
    assert_eq!(
        last(&harness, method::DEFINITION_CREATE),
        json!({
            "kind": "loop", "name": "careful", "place": {"in": "you"},
            "copy_of": {"name": "feature", "place": {"source": "shipped"}},
        })
    );
}

#[gpui::test]
fn copy_opens_the_form_with_a_name(cx: &mut TestAppContext) {
    let harness = open_from_the_session(cx);
    harness.hover("arm-rust-reviewer", cx);
    harness.click("copy-rust-reviewer", cx);
    press(&harness, "enter", cx);
    let sent = last(&harness, method::DEFINITION_CREATE);
    assert_eq!(sent["name"], "rust-reviewer-copy");
    assert_eq!(sent["copy_of"]["place"], in_api("rust-reviewer"));
}

#[gpui::test]
fn edit_opens_a_file_and_makes_your_own_copy_of_a_default(cx: &mut TestAppContext) {
    let harness = open_from_the_session(cx);
    assert!(!harness.is_on_screen("edit-rust-reviewer", cx));
    harness.hover("arm-rust-reviewer", cx);
    harness.click("edit-rust-reviewer", cx);
    assert_eq!(harness.calls_to(method::DEFINITION_CREATE), 0);
    assert_eq!(
        opened(cx),
        Some(format!("{API}/.tako/arms/rust-reviewer.yaml"))
    );
    harness.hover("arm-writer", cx);
    harness.click("edit-writer", cx);
    assert_eq!(
        last(&harness, method::DEFINITION_CREATE),
        json!({
            "kind": "arm", "name": "writer", "place": {"in": "you"},
            "copy_of": {"name": "writer", "place": {"source": "shipped"}},
        })
    );
    assert_eq!(
        opened(cx).as_deref(),
        Some("/Users/example/.tako/arms/writer.md")
    );
}

#[gpui::test]
fn your_default_loop_is_auto_until_you_pick_one(cx: &mut TestAppContext) {
    let harness = open_from_the_session(cx);
    harness.click("default-loop", cx);
    harness.click("choice-Auto", cx);
    assert!(harness.takod.settings_writes().is_empty());
    harness.click("default-loop", cx);
    harness.click("choice-Feature", cx);
    let writes = harness.takod.settings_writes();
    assert_eq!(writes.len(), 1);
    assert_eq!(writes[0].key, ["default_loop"]);
    assert_eq!(writes[0].value, json!("feature"));
    assert!(!harness.is_on_screen("default-loop-not-saved", cx));
}

#[gpui::test]
fn a_default_loop_that_isnt_saved_says_why(cx: &mut TestAppContext) {
    let harness = open_from_the_session(cx);
    let error = RpcError::invalid_request("The disk is full.");
    harness.takod.fail_next_setting_with(error);
    harness.click("default-loop", cx);
    harness.click("choice-Feature", cx);
    assert!(harness.is_on_screen("default-loop-not-saved", cx));
}

#[gpui::test]
fn a_second_click_closes_each_menu(cx: &mut TestAppContext) {
    let harness = open_from_the_session(cx);
    for button in ["show-this-repo", "default-loop", "turn-writer-off"] {
        opens_and_closes(&harness, button, "choice-menu", cx);
    }
    harness.click("loops-tab", cx);
    harness.click("new-definition", cx);
    opens_and_closes(&harness, "loop-to-copy", "choice-menu", cx);
    assert!(harness.is_on_screen("new-file", cx));
}

#[gpui::test]
fn enter_or_space_on_the_switch_closes_its_menu(cx: &mut TestAppContext) {
    let harness = open_from_the_session(cx);
    closes_with_the_keyboard(&harness, "turn-writer-off", "choice-menu", 11, cx);
}
