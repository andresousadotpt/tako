use gpui::{TestAppContext, VisualTestContext, px, size};
use serde_json::{Value, json};
use tako_protocol::{RpcError, method};
use tako_testkit::FakeTakod;

use super::{Harness, buttons::press};
use crate::workspace::Selection;

mod language_servers;

const API: &str = "github.com/acme/api";
const WEB: &str = "github.com/acme/web";
const INFRA: &str = "local/9f2c4e1";

fn own(repo: &str, dial: Value, default_loop: Value) -> Value {
    json!({"repo": repo, "learning_dial": dial, "default_loop": default_loop, "error": null})
}

fn settings() -> Value {
    json!({"repos": [
        own(API, json!("ship"), json!("feature")),
        own(WEB, json!("learn"), json!(null)),
        own(INFRA, json!(null), json!(null)),
    ]})
}

fn shipped(name: &str) -> Value {
    json!({"name": name, "place": {"source": "shipped"}, "content": {"loop": {
        "shown_name": null, "intent": null, "learning": "auto", "model": null, "entries": [],
    }}})
}

fn fake_takod() -> std::sync::Arc<FakeTakod> {
    let takod = FakeTakod::new();
    takod.set_reply(
        method::REPO_LIST,
        json!({
            "repos": [
                {"repo": INFRA, "folders": ["/Users/example/repos/infra"]},
                {"repo": API, "folders": ["/Users/example/repos/api", "/Users/example/work/api-fix"]},
                {"repo": WEB, "folders": ["/Users/example/repos/web"]},
                {"repo": "folder/12ab", "folders": ["/Users/example/notes"]},
            ],
            "last_used": {
                "/Users/example/repos/infra": 1,
                "/Users/example/repos/api": 2,
                "/Users/example/work/api-fix": 9,
                "/Users/example/repos/web": 5,
            },
        }),
    );
    takod.set_reply(method::REPO_SETTINGS_LIST, settings());
    takod.set_reply(
        method::LOOP_LIST,
        json!({"files": [shipped("feature"), shipped("debug")]}),
    );
    takod.set_reply(
        method::BUSINESS_KNOWLEDGE_LIST,
        json!({
            "file": "/Users/example/.tako/repos/github.com/acme/api/knowledge.md",
            "rules": ["Free plans keep 30 days of history.", "Pay in EUR."],
            "error": null,
        }),
    );
    takod
}

fn open(cx: &mut TestAppContext) -> Harness {
    open_with(fake_takod(), cx)
}

fn open_with(takod: std::sync::Arc<FakeTakod>, cx: &mut TestAppContext) -> Harness {
    let harness = Harness::start_with(cx, takod, true);
    harness.click("page-repos", cx);
    harness
}

fn open_in_a_narrow_window(cx: &mut TestAppContext) -> Harness {
    let harness = open(cx);
    resize_to(&harness, 900., cx);
    harness
}

fn resize_to(harness: &Harness, width: f32, cx: &mut TestAppContext) {
    let window = harness.window(cx).into();
    VisualTestContext::from_window(window, cx).simulate_resize(size(px(width), px(780.)));
    cx.run_until_parked();
}

fn last(harness: &Harness, method: &str) -> Value {
    harness.takod.sent(method).pop().unwrap()
}

fn top(harness: &Harness, selector: &'static str, cx: &mut TestAppContext) -> f32 {
    let mut window = VisualTestContext::from_window(harness.window(cx).into(), cx);
    f32::from(window.debug_bounds(selector).unwrap().top())
}

fn type_in_the_search(harness: &Harness, text: &str, cx: &mut TestAppContext) {
    harness.click("search-repos", cx);
    let window = harness.window(cx);
    cx.simulate_input(window.into(), text);
    cx.run_until_parked();
}

fn definitions_changed(harness: &Harness, cx: &mut TestAppContext) {
    harness.takod.notify_app(method::ARM_FILE_CHANGED, None);
    cx.run_until_parked();
}

#[gpui::test]
fn the_page_lists_your_repos_with_the_newest_first(cx: &mut TestAppContext) {
    let harness = open(cx);
    let api = top(&harness, "repo-github.com/acme/api", cx);
    let web = top(&harness, "repo-github.com/acme/web", cx);
    let infra = top(&harness, "repo-local/9f2c4e1", cx);
    assert!(api < web && web < infra);
    assert!(!harness.is_on_screen("repo-folder/12ab", cx));
    assert!(harness.is_on_screen("repos-count", cx));
    assert!(harness.is_on_screen("panel-of-github.com/acme/api", cx));
    assert!(harness.is_on_screen("same-remote", cx));
    assert!(harness.is_on_screen("kept-rule-1", cx));
    assert!(harness.is_on_screen("dial-ship-picked", cx));
}

#[gpui::test]
fn with_no_repos_the_page_says_how_one_gets_there(cx: &mut TestAppContext) {
    let harness = open_with(FakeTakod::new(), cx);
    assert!(harness.is_on_screen("no-repos-yet", cx));
    assert!(!harness.is_on_screen("search-repos", cx));
    assert!(!harness.is_on_screen("repos-count", cx));
    harness.click("start-a-session", cx);
    assert_eq!(harness.selection(cx), Selection::Home);
}

#[gpui::test]
fn a_click_shows_that_repo(cx: &mut TestAppContext) {
    let harness = open(cx);
    harness.click("repo-local/9f2c4e1", cx);
    assert!(harness.is_on_screen("panel-of-local/9f2c4e1", cx));
    assert!(harness.is_on_screen("dial-balanced-picked", cx));
    assert!(harness.is_on_screen("what-the-dial-does", cx));
    assert!(!harness.is_on_screen("same-remote", cx));
    let asked = last(&harness, method::BUSINESS_KNOWLEDGE_LIST);
    assert_eq!(asked, json!({"repo": INFRA}));
}

#[gpui::test]
fn the_loops_come_from_the_folder_you_used_last(cx: &mut TestAppContext) {
    let harness = open(cx);
    let sent = harness.takod.sent(method::LOOP_LIST);
    let folder = json!(["/Users/example/work/api-fix"]);
    assert!(
        sent.iter().any(|params| params["folders"] == folder),
        "{sent:?}"
    );
}

#[gpui::test]
fn the_search_and_the_filter_take_rows_away(cx: &mut TestAppContext) {
    let harness = open(cx);
    type_in_the_search(&harness, "we", cx);
    assert!(harness.is_on_screen("panel-of-github.com/acme/web", cx));
    assert!(!harness.is_on_screen("repo-github.com/acme/api", cx));
    type_in_the_search(&harness, "xyz", cx);
    assert!(harness.is_on_screen("no-repo-matches", cx));
    assert!(!harness.is_on_screen("learning-dial", cx));
    assert!(!harness.is_on_screen("under-the-repos", cx));
    harness.click("clear-the-search", cx);
    assert!(harness.is_on_screen("repo-github.com/acme/api", cx));
}

#[gpui::test]
fn a_filter_that_hides_the_matches_has_a_button_to_clear_it(cx: &mut TestAppContext) {
    let harness = open(cx);
    type_in_the_search(&harness, "web", cx);
    harness.click("filter-by-dial", cx);
    harness.click("choice-Ship", cx);
    assert!(!harness.is_on_screen("clear-the-search", cx));
    harness.click("clear-the-filter", cx);
    assert!(harness.is_on_screen("repo-github.com/acme/web", cx));
    assert!(!harness.is_on_screen("repo-github.com/acme/api", cx));
}

#[gpui::test]
fn use_my_default_takes_the_repos_own_dial_and_loop_away(cx: &mut TestAppContext) {
    let harness = open(cx);
    harness.click("use-my-dial", cx);
    assert_eq!(
        last(&harness, method::REPO_SETTINGS_SET),
        json!({"repo": API, "setting": "learning_dial", "value": null, "shown": "ship"})
    );
    harness.click("use-my-loop", cx);
    assert_eq!(
        last(&harness, method::REPO_SETTINGS_SET),
        json!({"repo": API, "setting": "default_loop", "value": null, "shown": "feature"})
    );
    assert!(harness.is_on_screen("dial-balanced-picked", cx));
    assert!(harness.is_on_screen("use-my-dial-already", cx));
    assert!(harness.is_on_screen("use-my-loop-already", cx));
    assert!(!harness.is_on_screen("use-my-dial", cx));
}

#[gpui::test]
fn use_my_default_that_fails_shows_the_repos_own_again(cx: &mut TestAppContext) {
    let harness = open(cx);
    harness.takod.fail_with(
        method::REPO_SETTINGS_SET,
        RpcError::internal("No space left on device"),
    );
    harness.click("use-my-dial", cx);
    assert!(harness.is_on_screen("repo-setting-not-saved", cx));
    assert!(harness.is_on_screen("dial-ship-picked", cx));
    assert!(harness.is_on_screen("use-my-dial", cx));
}

#[gpui::test]
fn a_narrow_window_shows_the_list_or_one_repo(cx: &mut TestAppContext) {
    let harness = open_in_a_narrow_window(cx);
    assert!(!harness.is_on_screen("learning-dial", cx));
    harness.click("repo-github.com/acme/web", cx);
    assert!(harness.is_on_screen("panel-of-github.com/acme/web", cx));
    assert!(!harness.is_on_screen("repos-list", cx));
    assert!(!harness.is_on_screen("search-repos", cx));
    harness.click("all-repos", cx);
    assert!(harness.is_on_screen("search-repos", cx));
    assert!(!harness.is_on_screen("learning-dial", cx));
}

#[gpui::test]
fn a_repo_stays_open_when_the_window_gets_wide_and_narrow_again(cx: &mut TestAppContext) {
    let harness = open_in_a_narrow_window(cx);
    harness.click("repo-github.com/acme/web", cx);
    resize_to(&harness, 1_440., cx);
    assert!(harness.is_on_screen("search-repos", cx));
    assert!(harness.is_on_screen("panel-of-github.com/acme/web", cx));
    resize_to(&harness, 900., cx);
    assert!(!harness.is_on_screen("search-repos", cx));
    assert!(harness.is_on_screen("panel-of-github.com/acme/web", cx));
}

#[gpui::test]
fn a_repo_with_no_rules_says_how_one_gets_there(cx: &mut TestAppContext) {
    let harness = open(cx);
    assert!(!harness.is_on_screen("no-rules-yet", cx));
    harness.takod.answer_again(method::BUSINESS_KNOWLEDGE_LIST);
    harness.click("repo-github.com/acme/web", cx);
    assert!(harness.is_on_screen("no-rules-yet", cx));
}

#[gpui::test]
fn the_dial_filter_shows_the_repos_where_that_dial_applies(cx: &mut TestAppContext) {
    let harness = open(cx);
    harness.click("filter-by-dial", cx);
    harness.click("choice-Balanced", cx);
    assert!(harness.is_on_screen("repo-local/9f2c4e1", cx));
    assert!(!harness.is_on_screen("repo-github.com/acme/api", cx));
    harness.click("filter-by-dial", cx);
    harness.click("choice-Any", cx);
    assert!(harness.is_on_screen("repo-github.com/acme/api", cx));
}

#[gpui::test]
fn sort_by_name_and_a_second_click_closes_the_menu(cx: &mut TestAppContext) {
    let harness = open(cx);
    harness.click("sort-repos", cx);
    assert!(harness.is_on_screen("choice-menu", cx));
    harness.click("sort-repos", cx);
    assert!(!harness.is_on_screen("choice-menu", cx));
    harness.click("sort-repos", cx);
    harness.click("choice-Name", cx);
    let infra = top(&harness, "repo-local/9f2c4e1", cx);
    assert!(infra < top(&harness, "repo-github.com/acme/web", cx));
}

#[gpui::test]
fn a_click_on_the_dial_saves_it_for_that_repo(cx: &mut TestAppContext) {
    let harness = open(cx);
    harness.click("dial-ship-picked", cx);
    assert_eq!(harness.calls_to(method::REPO_SETTINGS_SET), 0);
    harness.click("dial-learn", cx);
    assert_eq!(
        last(&harness, method::REPO_SETTINGS_SET),
        json!({"repo": API, "setting": "learning_dial", "value": "learn", "shown": "ship"})
    );
    assert!(harness.is_on_screen("dial-learn-picked", cx));
}

#[gpui::test]
fn you_can_pick_a_dial_with_the_keyboard(cx: &mut TestAppContext) {
    let harness = open(cx);
    harness.click("search-repos", cx);
    let (sort_and_filter, repos, use_my_default, learn_and_balanced) = (2, 3, 1, 2);
    for _ in 0..sort_and_filter + repos + use_my_default + learn_and_balanced {
        press(&harness, "tab", cx);
    }
    press(&harness, "enter", cx);
    let sent = last(&harness, method::REPO_SETTINGS_SET);
    assert_eq!(sent["value"], json!("balanced"));
}

#[gpui::test]
fn the_default_loop_menu_saves_the_loop_you_pick(cx: &mut TestAppContext) {
    let harness = open(cx);
    harness.click("repo-github.com/acme/web", cx);
    harness.click("repo-default-loop", cx);
    harness.click("choice-Debug", cx);
    assert_eq!(
        last(&harness, method::REPO_SETTINGS_SET),
        json!({"repo": WEB, "setting": "default_loop", "value": "debug", "shown": null})
    );
}

#[gpui::test]
fn a_save_that_fails_says_why_and_shows_the_files_value(cx: &mut TestAppContext) {
    let harness = open(cx);
    harness.takod.fail_with(
        method::REPO_SETTINGS_SET,
        RpcError::internal("No space left on device"),
    );
    harness.click("dial-learn", cx);
    assert!(harness.is_on_screen("repo-setting-not-saved", cx));
    assert!(harness.is_on_screen("dial-ship-picked", cx));
    harness.takod.answer_again(method::REPO_SETTINGS_SET);
    harness.click("dial-learn", cx);
    assert!(!harness.is_on_screen("repo-setting-not-saved", cx));
}

#[gpui::test]
fn a_value_you_changed_in_the_file_shows_and_isnt_an_error(cx: &mut TestAppContext) {
    let harness = open(cx);
    let key = vec!["learning_dial".to_string()];
    harness.takod.fail_with(
        method::REPO_SETTINGS_SET,
        RpcError::settings_conflict(key, json!("balanced")),
    );
    let mut changed = settings();
    changed["repos"][0]["learning_dial"] = json!("balanced");
    harness.takod.set_reply(method::REPO_SETTINGS_LIST, changed);
    harness.click("dial-learn", cx);
    assert!(harness.is_on_screen("dial-balanced-picked", cx));
    assert!(!harness.is_on_screen("repo-setting-not-saved", cx));
}

#[gpui::test]
fn a_change_outside_tako_shows_at_once(cx: &mut TestAppContext) {
    let harness = open(cx);
    let mut changed = settings();
    changed["repos"][0]["learning_dial"] = json!("learn");
    harness.takod.set_reply(method::REPO_SETTINGS_LIST, changed);
    definitions_changed(&harness, cx);
    assert!(harness.is_on_screen("dial-learn-picked", cx));
}

#[gpui::test]
fn a_repo_with_a_broken_file_cant_be_changed(cx: &mut TestAppContext) {
    let takod = fake_takod();
    let mut broken = settings();
    broken["repos"][0] = json!({
        "repo": API, "learning_dial": null, "default_loop": null,
        "error": {
            "path": "/Users/example/.tako/repos/github.com/acme/api/settings.yaml",
            "line": 3, "column": null, "message": "a tab can't start a line",
        },
    });
    takod.set_reply(method::REPO_SETTINGS_LIST, broken);
    let harness = open_with(takod, cx);
    assert!(harness.is_on_screen("repo-settings-broken", cx));
    assert!(harness.is_on_screen("open-the-file", cx));
    assert!(!harness.is_on_screen("use-my-dial", cx));
    assert!(!harness.is_on_screen("use-my-dial-already", cx));
    harness.click("dial-learn", cx);
    harness.click("repo-default-loop", cx);
    assert!(!harness.is_on_screen("choice-menu", cx));
    assert_eq!(harness.calls_to(method::REPO_SETTINGS_SET), 0);
    harness.click("ask-about-file", cx);
    let asked = last(&harness, method::ERROR_ASK);
    let file = "/Users/example/.tako/repos/github.com/acme/api/settings.yaml";
    assert_eq!(asked["source"], json!({"kind": "file", "path": file}));
    assert_eq!(asked["shown"]["message"], "tako can't read settings.yaml");
}

#[gpui::test]
fn a_value_tako_cant_read_says_so_until_you_pick_one(cx: &mut TestAppContext) {
    let takod = fake_takod();
    let mut wrong = settings();
    wrong["repos"][0]["learning_dial"] = json!("deep");
    takod.set_reply(method::REPO_SETTINGS_LIST, wrong);
    let harness = open_with(takod, cx);
    assert!(harness.is_on_screen("cant-read-repo-setting", cx));
    assert!(!harness.is_on_screen("what-the-dial-does", cx));
    assert!(!harness.is_on_screen("use-my-dial", cx));
    harness.click("dial-balanced", cx);
    let sent = last(&harness, method::REPO_SETTINGS_SET);
    assert_eq!(sent["value"], json!("balanced"));
    assert_eq!(sent["shown"], json!("deep"));
    assert!(!harness.is_on_screen("cant-read-repo-setting", cx));
}

#[gpui::test]
fn rules_you_cant_read_have_a_box_with_the_file(cx: &mut TestAppContext) {
    let takod = fake_takod();
    let file = "/Users/example/.tako/repos/github.com/acme/api/knowledge.md";
    takod.set_reply(
        method::BUSINESS_KNOWLEDGE_LIST,
        json!({"file": file, "rules": [], "error": {
            "path": file, "line": null, "column": null, "message": "Permission denied",
        }}),
    );
    let harness = open_with(takod, cx);
    assert!(harness.is_on_screen("cant-read-the-rules", cx));
    assert!(harness.is_on_screen("open-the-file", cx));
    harness.click("ask-about-file", cx);
    let asked = last(&harness, method::ERROR_ASK);
    assert_eq!(asked["source"], json!({"kind": "file", "path": file}));
}

#[gpui::test]
fn a_list_that_fails_can_be_asked_for_again(cx: &mut TestAppContext) {
    let takod = fake_takod();
    takod.fail_with(
        method::REPO_SETTINGS_LIST,
        RpcError::internal("Permission denied"),
    );
    let harness = open_with(takod, cx);
    assert!(harness.is_on_screen("cant-list-repos", cx));
    assert!(!harness.is_on_screen("learning-dial", cx));
    harness.click("ask-about-repo_settings", cx);
    let asked = last(&harness, method::ERROR_ASK);
    assert_eq!(asked["source"], json!({"kind": "repo_settings"}));
    harness
        .takod
        .set_reply(method::REPO_SETTINGS_LIST, settings());
    harness.click("list-again", cx);
    assert!(!harness.is_on_screen("cant-list-repos", cx));
    assert!(harness.is_on_screen("dial-ship-picked", cx));
}

#[gpui::test]
fn your_own_dial_applies_where_the_repo_has_none(cx: &mut TestAppContext) {
    let takod = fake_takod();
    let mut yours = serde_json::Map::new();
    yours.insert("learning_dial".to_string(), json!("learn"));
    takod.set_settings_file(yours);
    let harness = open_with(takod, cx);
    harness.click("repo-local/9f2c4e1", cx);
    assert!(harness.is_on_screen("dial-learn-picked", cx));

    let mut yours = serde_json::Map::new();
    yours.insert("learning_dial".to_string(), json!("ship"));
    harness.takod.set_settings_file(yours);
    harness.takod.notify_app(
        method::SETTINGS_CHANGED,
        Some(json!({"keys": [["learning_dial"]]})),
    );
    cx.run_until_parked();
    assert!(harness.is_on_screen("dial-ship-picked", cx));
}
