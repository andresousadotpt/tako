use super::*;
use crate::ui_tests::buttons;

const BUTTON: &str = "make-it-a-repo";
const CARD: &str = "repo-card";
const OUTPUT: &str = "repo-card-output";
const NOTHING_CHANGED: &str = "repo-card-nothing-changed";

fn can_be_a_repo(mut folder: Value) -> Value {
    folder["can_be_a_repo"] = json!(true);
    folder
}

fn row(path: &str, files: u32, why_not: Option<&str>) -> Value {
    json!({"path": path, "files": files, "bytes": 12 * 1024 * 1024, "why_not": why_not})
}

fn list(rows: &[Value], revision: &str) -> Value {
    json!({"has_git": false, "rows": rows, "revision": revision})
}

fn usual_rows() -> Vec<Value> {
    vec![
        row("src/", 4, None),
        row("Cargo.toml", 1, None),
        row(".env", 1, Some("often_holds_secrets")),
        row("data/words.bin", 1, Some("too_large")),
        row("old/", 0, Some("repo_of_its_own")),
    ]
}

fn harness_with(rows: &[Value], cx: &mut TestAppContext) -> Harness {
    let harness = open_with(&[can_be_a_repo(course(&[change("a.ts", 2)]))], cx);
    let takod = &harness.takod;
    takod.set_reply(method::REPO_FIRST_COMMIT, list(rows, "one"));
    takod.set_reply(method::REPO_MAKE, json!({"repo": "local/9f2c"}));
    harness
}

fn open_card(cx: &mut TestAppContext) -> Harness {
    let harness = harness_with(&usual_rows(), cx);
    harness.click(BUTTON, cx);
    assert!(harness.is_on_screen(CARD, cx));
    harness
}

fn made(harness: &Harness) -> Vec<Value> {
    harness.takod.sent(method::REPO_MAKE)
}

fn asked_for(leave_out: &[&str], revision: &str) -> Value {
    json!({
        "session": "api",
        "folder": COURSE,
        "leave_out": leave_out,
        "revision": revision,
    })
}

fn git_failed() -> RpcError {
    RpcError::git_failed(tako_protocol::worktree::GitFailedData {
        command: Some("git write-tree".to_string()),
        exit: Some(128),
        output: "fatal: No space left on device".to_string(),
        repo: None,
    })
}

#[gpui::test]
fn the_button_is_right_of_undo_all(cx: &mut TestAppContext) {
    let mut both = can_be_a_repo(course(&[change("a.ts", 2)]));
    both["can_redo"] = json!(true);
    let harness = open_with(&[both], cx);
    let left_to_right = ["redo", "undo-all", BUTTON].map(|name| bounds(&harness, name, cx));
    assert!(left_to_right[0].right() < left_to_right[1].left());
    assert!(left_to_right[1].right() < left_to_right[2].left());

    let harness = open_with(&[course(&[change("a.ts", 2)])], cx);
    assert!(!harness.is_on_screen(BUTTON, cx));
}

#[gpui::test]
fn with_no_changes_the_button_is_still_there(cx: &mut TestAppContext) {
    let harness = open_with(&[can_be_a_repo(course(&[]))], cx);
    let tab = bounds(&harness, AS_IT_WAS, cx);
    assert!(tab.contains(&bounds(&harness, BUTTON, cx).center()));

    let mut other = can_be_a_repo(course(&[]));
    other["worktree"] = json!("/w/notes");
    let harness = open_with(&[course(&[]), other], cx);
    let bar = bounds(&harness, "since-notes", cx);
    assert!(bar.contains(&bounds(&harness, BUTTON, cx).center()));
}

#[gpui::test]
fn the_button_is_gray_while_an_arm_works(cx: &mut TestAppContext) {
    let takod = takod_with(&[can_be_a_repo(course(&[]))]);
    let arm = listed_arm("writer", "claude-code", true);
    takod.set_reply(method::SESSION_GET, api_session(vec![arm]));
    let harness = open(takod, cx);
    harness.click("make-it-a-repo-waits", cx);
    assert!(harness.takod.sent(method::REPO_FIRST_COMMIT).is_empty());
}

#[gpui::test]
fn it_sends_exactly_what_isnt_checked(cx: &mut TestAppContext) {
    let harness = open_card(cx);
    assert_eq!(
        harness.takod.sent(method::REPO_FIRST_COMMIT),
        [json!({"session": "api", "folder": COURSE})]
    );
    harness.click("first-commit-Cargo.toml", cx);
    harness.click("check-.env", cx);
    harness.click("first-commit-src/", cx);
    harness.click("first-commit-src/", cx);
    harness.click("first-commit-old/", cx);
    harness.click("make-the-repo", cx);
    let left_out = ["Cargo.toml", "data/words.bin", "old/"];
    assert_eq!(made(&harness), [asked_for(&left_out, "one")]);
    assert!(!harness.is_on_screen(CARD, cx));
}

#[gpui::test]
fn skip_git_and_escape_make_nothing_and_enter_picks_nothing(cx: &mut TestAppContext) {
    let harness = open_card(cx);
    harness.press_keys("enter", cx);
    assert!(harness.is_on_screen(CARD, cx));
    harness.press_keys("escape", cx);
    assert!(!harness.is_on_screen(CARD, cx));
    harness.click(BUTTON, cx);
    harness.click("skip-git", cx);
    assert!(!harness.is_on_screen(CARD, cx));
    assert!(harness.is_on_screen(BUTTON, cx));
    assert!(made(&harness).is_empty());
}

#[gpui::test]
fn the_keyboard_reaches_each_check_box_and_button(cx: &mut TestAppContext) {
    let harness = open_card(cx);
    buttons::press(&harness, "tab enter", cx);
    buttons::press(&harness, "tab tab tab tab tab enter", cx);
    let left_out = [".env", "data/words.bin", "old/", "src/"];
    assert_eq!(made(&harness), [asked_for(&left_out, "one")]);
}

#[gpui::test]
fn a_list_that_changed_asks_again_and_keeps_your_checks(cx: &mut TestAppContext) {
    let harness = open_card(cx);
    harness.click("first-commit-Cargo.toml", cx);
    harness.click("first-commit-.env", cx);
    let changed = RpcError::first_commit_changed("course");
    harness.takod.fail_with(method::REPO_MAKE, changed);
    let mut rows = usual_rows();
    rows.insert(2, row("new.md", 1, None));
    rows.push(row("key.pem", 1, Some("often_holds_secrets")));
    let reply = list(&rows, "two");
    harness.takod.set_reply(method::REPO_FIRST_COMMIT, reply);
    assert!(!harness.is_on_screen("first-commit-changed", cx));
    harness.click("make-the-repo", cx);
    assert!(harness.is_on_screen("first-commit-changed", cx));

    harness.click("make-the-repo", cx);
    let left_out = ["Cargo.toml", "data/words.bin", "key.pem", "old/"];
    assert_eq!(made(&harness)[1], asked_for(&left_out, "two"));
}

#[gpui::test]
fn a_file_that_grew_too_large_isnt_checked_any_more(cx: &mut TestAppContext) {
    let harness = harness_with(&[row("words.txt", 1, None)], cx);
    harness.click(BUTTON, cx);
    let changed = RpcError::first_commit_changed("course");
    harness.takod.fail_with(method::REPO_MAKE, changed);
    let grown = list(&[row("words.txt", 1, Some("too_large"))], "two");
    harness.takod.set_reply(method::REPO_FIRST_COMMIT, grown);
    harness.click("make-the-repo", cx);
    harness.click("make-the-repo", cx);
    assert_eq!(made(&harness)[0], asked_for(&[], "one"));
    assert_eq!(made(&harness)[1], asked_for(&["words.txt"], "two"));
}

#[gpui::test]
fn a_failed_git_shows_its_output_and_tries_again(cx: &mut TestAppContext) {
    let harness = open_card(cx);
    harness.click("first-commit-Cargo.toml", cx);
    harness.takod.fail_with(method::REPO_MAKE, git_failed());
    harness.click("make-the-repo", cx);
    assert!(harness.is_on_screen(OUTPUT, cx));
    assert!(harness.is_on_screen(NOTHING_CHANGED, cx));
    harness.click("repo-card-again", cx);
    assert_eq!(made(&harness).len(), 2);
    assert_eq!(made(&harness)[0], made(&harness)[1]);

    harness.click("repo-card-ask", cx);
    let asked = harness.takod.sent(method::ERROR_ASK).pop().unwrap();
    let source = json!({"kind": "worktree", "session": "api", "worktree": COURSE, "path": null});
    assert_eq!(asked["source"], source);
    assert_eq!(
        asked["shown"]["output"],
        "git write-tree\nfatal: No space left on device"
    );
    harness.press_keys("escape", cx);
    assert!(!harness.is_on_screen(CARD, cx));
}

#[gpui::test]
fn a_repo_that_may_exist_never_says_nothing_changed(cx: &mut TestAppContext) {
    let unknown: [fn(&FakeTakod); 3] = [
        |takod| takod.time_out_on(method::REPO_MAKE),
        |takod| takod.close_on(method::REPO_MAKE),
        |takod| takod.fail_with(method::REPO_MAKE, RpcError::internal("can't read it")),
    ];
    for ends in unknown {
        let harness = open_card(cx);
        ends(&harness.takod);
        harness.click("make-the-repo", cx);
        assert!(harness.is_on_screen(OUTPUT, cx));
        assert!(!harness.is_on_screen(NOTHING_CHANGED, cx));

        harness.takod.fail_with(method::REPO_MAKE, git_failed());
        harness.click("repo-card-again", cx);
        assert_eq!(made(&harness).len(), 2);
        assert!(!harness.is_on_screen(NOTHING_CHANGED, cx));
    }
}

#[gpui::test]
fn a_failed_ask_says_so_in_the_card(cx: &mut TestAppContext) {
    let harness = open_card(cx);
    harness.takod.fail_with(method::REPO_MAKE, git_failed());
    let refused = RpcError::invalid_request("No agent is ready.");
    harness.takod.fail_with(method::ERROR_ASK, refused);
    harness.click("make-the-repo", cx);
    harness.click("repo-card-ask", cx);
    assert!(harness.is_on_screen("repo-card-ask-error", cx));
}

#[gpui::test]
fn a_list_that_cant_load_says_why_under_the_bar(cx: &mut TestAppContext) {
    let harness = harness_with(&usual_rows(), cx);
    harness
        .takod
        .fail_with(method::REPO_FIRST_COMMIT, git_failed());
    harness.click(BUTTON, cx);
    assert!(!harness.is_on_screen(CARD, cx));
    assert!(harness.is_on_screen("undo-problem", cx));
    harness.click("close-undo-problem", cx);
    assert!(harness.is_on_screen(BUTTON, cx));
}

#[gpui::test]
fn an_empty_folder_has_no_list(cx: &mut TestAppContext) {
    let harness = harness_with(&[], cx);
    harness.click(BUTTON, cx);
    assert!(!harness.is_on_screen("first-commit-files", cx));
    harness.click("make-the-repo", cx);
    assert_eq!(made(&harness), [asked_for(&[], "one")]);
}
