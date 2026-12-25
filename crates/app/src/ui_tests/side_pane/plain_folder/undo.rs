use tako_protocol::folder::YourChangesData;

use super::*;
use crate::ui_tests::buttons;

const UNDO_FILE: &str = "undo-/w/course/a.ts";
const QUESTION: &str = "undo-question";
const PROBLEM: &str = "undo-problem";

fn with_arm(shown: &[Value], arm: Value, cx: &mut TestAppContext) -> Harness {
    let takod = takod_with(shown);
    takod.set_reply(method::SESSION_GET, api_session(vec![arm]));
    for folder in [API, COURSE] {
        takod.set_diff(Path::new(folder), "a.ts", diff(2, 1));
    }
    open(takod, cx)
}

fn can_redo(mut folder: Value) -> Value {
    folder["can_redo"] = json!(true);
    folder
}

fn asked(paths: &Value, lose_yours: &Value, keep_yours: bool) -> Value {
    json!({
        "session": "api",
        "folder": COURSE,
        "paths": paths,
        "lose_yours": lose_yours,
        "keep_yours": keep_yours,
    })
}

fn you_changed(files: &[&str]) -> RpcError {
    RpcError::undo_loses_your_changes(YourChangesData {
        files: files.iter().map(ToString::to_string).collect(),
        more_files: 0,
        after: Some(tako_protocol::arm::ArmId("writer".to_string())),
        revision: Some("8f3c1a2e".to_string()),
    })
}

fn sent(harness: &Harness) -> Vec<Value> {
    harness.takod.sent(method::FOLDER_UNDO)
}

#[gpui::test]
fn a_file_and_the_bar_have_undo(cx: &mut TestAppContext) {
    let shown = [
        worktree(API, "writer", &[change("a.ts", 2)]),
        course(&[change("a.ts", 2)]),
    ];
    let harness = open_with(&shown, cx);
    assert!(!harness.is_on_screen("undo-/w/api/a.ts", cx));
    assert!(!harness.is_on_screen("redo", cx));
    let bar = bounds(&harness, SINCE, cx);
    let undo_all = bounds(&harness, "undo-all", cx);
    assert!(bar.contains(&undo_all.center()));
    let header = bounds(&harness, "file-/w/course/a.ts", cx);
    let undo = bounds(&harness, UNDO_FILE, cx);
    assert_eq!(undo.right(), header.right() - px(16.));

    harness.click(UNDO_FILE, cx);
    harness.click("undo-all", cx);
    assert_eq!(
        sent(&harness),
        [
            asked(&json!(["a.ts"]), &json!(null), false),
            asked(&json!(null), &json!(null), false),
        ]
    );
    assert!(!harness.is_on_screen(PROBLEM, cx));
}

#[gpui::test]
fn undo_is_gray_while_an_arm_can_write(cx: &mut TestAppContext) {
    let mut attached = listed_arm("writer", "claude-code", false);
    attached["state"] = json!("attached");
    for arm in [listed_arm("writer", "claude-code", true), attached] {
        let harness = with_arm(&[course(&[change("a.ts", 2)])], arm, cx);
        assert!(harness.is_on_screen("undo-all-waits", cx));
        assert!(harness.is_on_screen("undo-waits-/w/course/a.ts", cx));
        harness.click("undo-all-waits", cx);
        harness.click("undo-waits-/w/course/a.ts", cx);
        assert!(sent(&harness).is_empty());
    }
    let mut reads = listed_arm("writer", "claude-code", true);
    reads["mode"] = json!({"arm": "writer", "mode": "read_only", "grayed_out": [], "reason": null});
    let harness = with_arm(&[course(&[change("a.ts", 2)])], reads, cx);
    assert!(harness.is_on_screen("undo-all", cx));
}

#[gpui::test]
fn your_change_to_one_file_asks_first(cx: &mut TestAppContext) {
    let harness = open_with(&[course(&[change("a.ts", 2)])], cx);
    let takod = &harness.takod;
    takod.fail_with(method::FOLDER_UNDO, you_changed(&["a.ts"]));
    harness.click(UNDO_FILE, cx);
    let card = bounds(&harness, QUESTION, cx);
    assert!(card.top() > bounds(&harness, SINCE, cx).bottom());
    assert!(card.bottom() < bounds(&harness, "file-/w/course/a.ts", cx).top());
    harness.click("keep-yours", cx);
    assert!(!harness.is_on_screen(QUESTION, cx));
    assert_eq!(sent(&harness).len(), 1);

    harness.click(UNDO_FILE, cx);
    harness.click("lose-yours", cx);
    let last = sent(&harness).pop().unwrap();
    assert_eq!(last, asked(&json!(["a.ts"]), &json!("8f3c1a2e"), false));
    assert!(harness.is_on_screen(QUESTION, cx));
}

#[gpui::test]
fn keep_them_undoes_the_others_and_escape_undoes_nothing(cx: &mut TestAppContext) {
    let harness = open_with(&[course(&[change("a.ts", 2)])], cx);
    let yours = you_changed(&["a.ts", "b.ts"]);
    harness.takod.fail_with(method::FOLDER_UNDO, yours);
    harness.click("undo-all", cx);
    assert!(harness.is_on_screen("your-changed-files", cx));
    harness.press_keys("escape", cx);
    assert!(!harness.is_on_screen(QUESTION, cx));
    assert_eq!(sent(&harness).len(), 1);

    harness.click("undo-all", cx);
    harness.click("keep-yours", cx);
    let last = sent(&harness).pop().unwrap();
    assert_eq!(last, asked(&json!(null), &json!(null), true));
}

#[gpui::test]
fn redo_shows_after_undo_all_and_after_one_file(cx: &mut TestAppContext) {
    let harness = open_with(&[can_redo(course(&[]))], cx);
    assert!(harness.is_on_screen(AS_IT_WAS, cx));
    harness.click("redo", cx);
    let folder = json!({"session": "api", "folder": COURSE});
    assert_eq!(harness.takod.sent(method::FOLDER_REDO), [folder]);

    let harness = open_with(&[can_redo(course(&[change("a.ts", 2)]))], cx);
    let (redo, undo_all) = (
        bounds(&harness, "redo", cx),
        bounds(&harness, "undo-all", cx),
    );
    assert!(redo.right() < undo_all.left());

    let mut other = can_redo(course(&[]));
    other["arms"] = json!([]);
    let harness = open_with(&[worktree(API, "writer", &[]), other], cx);
    assert!(harness.is_on_screen("no-changes", cx));
    assert!(harness.is_on_screen("redo", cx));
    assert!(!harness.is_on_screen("undo-all", cx));
}

#[gpui::test]
fn what_didnt_come_back_shows_until_you_close_it(cx: &mut TestAppContext) {
    let harness = open_with(&[course(&[change("a.ts", 2)])], cx);
    let done = json!({
        "files": [],
        "more_files": 0,
        "not_put_back": [{"path": "a.ts", "why": "changed_again"}],
        "more_not_put_back": 0,
    });
    harness.takod.set_reply(method::FOLDER_UNDO, done);
    harness.click("undo-all", cx);
    assert!(harness.is_on_screen(PROBLEM, cx));
    harness.click("close-undo-problem", cx);
    assert!(!harness.is_on_screen(PROBLEM, cx));

    let changed = RpcError::redo_loses_your_changes(YourChangesData {
        files: vec!["a.ts".to_string()],
        more_files: 0,
        after: None,
        revision: None,
    });
    let harness = open_with(&[can_redo(course(&[]))], cx);
    harness.takod.fail_with(method::FOLDER_REDO, changed);
    harness.click("redo", cx);
    assert!(harness.is_on_screen(PROBLEM, cx));
    assert!(!harness.is_on_screen(QUESTION, cx));
}

#[gpui::test]
fn undo_on_a_side_effect_doesnt_open_its_row(cx: &mut TestAppContext) {
    let takod = takod_with(&[course(&[change("a.ts", 2), change("b.ts", 1)])]);
    takod.set_reply(
        method::SESSION_GET,
        api_session(vec![listed_arm("writer", "claude-code", false)]),
    );
    for path in ["a.ts", "b.ts"] {
        takod.set_diff(Path::new(COURSE), path, diff(2, 1));
    }
    let entry = |path: &str| json!({"repo": "folder/9f2c1e0", "worktree": COURSE, "what": null, "paths": [path]});
    takod.set_reply(
        method::STORY_GET,
        json!({"why": [], "main": [entry("b.ts")], "side_effects": [entry("a.ts")], "revision": 1}),
    );
    let harness = open(takod, cx);
    let row = "row:/w/course/a.ts";
    assert_eq!(added_lines(&harness, 0, cx), 0);
    harness.click(UNDO_FILE, cx);
    assert_eq!(sent(&harness).len(), 1);
    assert_eq!(added_lines(&harness, 0, cx), 0);
    harness.click(row, cx);
    assert_eq!(added_lines(&harness, 0, cx), 2);
}

#[gpui::test]
fn the_card_waits_too_when_an_arm_starts(cx: &mut TestAppContext) {
    let harness = open_with(&[course(&[change("a.ts", 2)])], cx);
    harness
        .takod
        .fail_with(method::FOLDER_UNDO, you_changed(&["a.ts"]));
    harness.click(UNDO_FILE, cx);
    let started = json!({"arm": "writer"});
    harness
        .takod
        .notify_app(method::ARM_TURN_STARTED, Some(started));
    cx.run_until_parked();
    assert!(harness.is_on_screen("lose-yours-waits", cx));
    harness.click("lose-yours-waits", cx);
    assert_eq!(sent(&harness).len(), 1);
    harness.click("keep-yours", cx);
    assert!(!harness.is_on_screen(QUESTION, cx));
}

#[gpui::test]
fn escape_closes_each_card_and_enter_never_picks_an_answer(cx: &mut TestAppContext) {
    let harness = open_with(&[course(&[change("a.ts", 2)])], cx);
    let yours = you_changed(&["a.ts", "b.ts"]);
    harness.takod.fail_with(method::FOLDER_UNDO, yours);
    for (asked, opens_the_card) in [UNDO_FILE, "undo-all"].into_iter().enumerate() {
        harness.click(opens_the_card, cx);
        for keys in ["enter", "space", "cmd-enter"] {
            buttons::press(&harness, keys, cx);
            assert!(harness.is_on_screen(QUESTION, cx), "{keys}");
        }
        buttons::press(&harness, "escape", cx);
        assert!(!harness.is_on_screen(QUESTION, cx));
        buttons::press(&harness, "enter", cx);
        assert_eq!(sent(&harness).len(), asked + 1);
    }
}

#[gpui::test]
fn tab_goes_to_the_dark_button_first(cx: &mut TestAppContext) {
    let harness = open_with(&[course(&[change("a.ts", 2)])], cx);
    let yours = you_changed(&["a.ts"]);
    harness.takod.fail_with(method::FOLDER_UNDO, yours);
    harness.click(UNDO_FILE, cx);
    buttons::press(&harness, "tab enter", cx);
    assert!(!harness.is_on_screen(QUESTION, cx));
    assert_eq!(sent(&harness).len(), 1);
}
