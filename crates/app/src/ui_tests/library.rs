use std::os::unix::fs::symlink;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use std::{env, fs};

use gpui::{TestAppContext, VisualTestContext};
use serde_json::{Value, json};
use tako_protocol::{RpcError, method};
use tako_testkit::FakeTakod;

use super::Harness;
use crate::settings_page::sections::Section;

const HANDBOOK: &str = "/Users/example/handbook";
const SPECS: &str = "/Users/example/specs";

fn root(path: &str, state: &str, files: u64, error: Option<&str>) -> Value {
    json!({
        "root": path, "kind": "library", "state": state,
        "files": files, "total": 100, "error": error, "meaning": meaning("off"),
    })
}

fn meaning(state: &str) -> Value {
    json!({"state": state, "done": 32, "total": 50, "seconds_left": 20, "error": null})
}

fn read_by_meaning(path: &str, state: &str) -> Value {
    let mut root = root(path, "ready", 100, None);
    root["meaning"] = meaning(state);
    root
}

fn statuses(roots: Vec<Value>) -> Value {
    json!({"rebuilding": false, "roots": roots})
}

fn hit(path: &str, line: u32) -> Value {
    json!({
        "path": path, "start_line": 1, "end_line": 60, "symbol": null,
        "lang": null, "repo": null, "line": line, "text": "The rate limit is 60.", "by_meaning": false,
    })
}

fn takod_with(folders: &[&str], roots: Vec<Value>) -> Arc<FakeTakod> {
    let takod = FakeTakod::new();
    let settings = json!({"knowledge_library": folders});
    takod.set_settings_file(settings.as_object().cloned().unwrap());
    takod.set_reply(method::INDEX_STATUS, statuses(roots));
    takod
}

fn open(takod: Arc<FakeTakod>, cx: &mut TestAppContext) -> Harness {
    let harness = Harness::start_with(cx, takod, true);
    harness.click("open-settings", cx);
    harness.click(Section::KnowledgeLibrary.id(), cx);
    harness
}

fn pick(harness: &Harness, folders: &[&str], cx: &mut TestAppContext) {
    harness.click("link-folder", cx);
    let folders: Vec<PathBuf> = folders.iter().map(PathBuf::from).collect();
    cx.simulate_path_prompt_response(|_| Some(folders));
    cx.run_until_parked();
}

fn search(harness: &Harness, text: &str, cx: &mut TestAppContext) {
    harness.click("library-search", cx);
    let mut window = VisualTestContext::from_window(harness.window(cx).into(), cx);
    window.simulate_input(text);
    cx.executor().advance_clock(Duration::from_millis(150));
    cx.run_until_parked();
}

fn saved(harness: &Harness) -> Option<Value> {
    saved_in(harness, "knowledge_library")
}

fn saved_in(harness: &Harness, key: &str) -> Option<Value> {
    let writes = harness.takod.settings_writes();
    let last = writes.into_iter().rfind(|write| write.key == [key]);
    last.map(|write| write.value)
}

#[gpui::test]
fn with_nothing_linked_you_link_folders(cx: &mut TestAppContext) {
    let harness = open(takod_with(&[], Vec::new()), cx);
    assert!(harness.is_on_screen("nothing-linked", cx));
    assert!(!harness.is_on_screen("library-search", cx));
    pick(&harness, &[HANDBOOK, SPECS], cx);
    assert_eq!(saved(&harness), Some(json!([HANDBOOK, SPECS])));
    assert!(harness.is_on_screen("library-folder-/Users/example/specs", cx));
    assert!(harness.is_on_screen("library-search", cx));
}

#[gpui::test]
fn a_folder_inside_a_linked_one_isnt_added(cx: &mut TestAppContext) {
    let harness = open(takod_with(&[HANDBOOK], Vec::new()), cx);
    pick(&harness, &["/Users/example/handbook/docs", HANDBOOK], cx);
    assert_eq!(saved(&harness), None);
    assert!(!harness.is_on_screen("cant-link", cx));
}

#[gpui::test]
fn your_home_folder_is_too_big_to_link(cx: &mut TestAppContext) {
    let harness = open(takod_with(&[], Vec::new()), cx);
    let home = env::home_dir().unwrap();
    pick(&harness, &[home.to_str().unwrap()], cx);
    assert_eq!(saved(&harness), None);
    assert!(harness.is_on_screen("cant-link", cx));
    harness.click("pick-another-folder", cx);
    assert!(!harness.is_on_screen("cant-link", cx));
    cx.simulate_path_prompt_response(|_| None);
}

#[gpui::test]
fn unlink_shows_under_the_mouse_and_drops_only_that_folder(cx: &mut TestAppContext) {
    let roots = vec![
        root(HANDBOOK, "ready", 100, None),
        root(SPECS, "ready", 100, None),
    ];
    let harness = open(takod_with(&[HANDBOOK, SPECS], roots), cx);
    let unlink = "unlink-/Users/example/handbook";
    assert!(!harness.is_on_screen(unlink, cx));
    harness.hover("library-folder-/Users/example/handbook", cx);
    assert!(harness.is_on_screen(unlink, cx));
    harness.click(unlink, cx);
    assert_eq!(saved(&harness), Some(json!([SPECS])));
    assert!(!harness.is_on_screen("library-folder-/Users/example/handbook", cx));
}

#[gpui::test]
fn unlink_works_with_the_keyboard(cx: &mut TestAppContext) {
    let roots = vec![root(SPECS, "ready", 100, None)];
    let harness = open(takod_with(&[SPECS], roots), cx);
    let unlink = "unlink-/Users/example/specs";
    harness.click("library-search", cx);
    super::buttons::press(&harness, "tab", cx);
    assert!(harness.is_on_screen(unlink, cx));
    super::buttons::press(&harness, "enter", cx);
    assert_eq!(saved(&harness), Some(json!([])));
    assert!(harness.is_on_screen("nothing-linked", cx));
}

#[gpui::test]
fn a_folder_that_stops_says_so_and_you_ask_an_agent(cx: &mut TestAppContext) {
    let takod = takod_with(&[SPECS], vec![root(SPECS, "indexing", 40, None)]);
    let harness = open(takod, cx);
    assert!(!harness.is_on_screen("folders-stopped", cx));
    let stopped = root(SPECS, "stopped", 0, Some("No space left on the disk."));
    harness
        .takod
        .set_reply(method::INDEX_STATUS, statuses(vec![stopped]));
    let progress = json!({
        "root": SPECS, "files": 0, "total": 0, "state": "stopped", "meaning": meaning("off"),
    });
    harness
        .takod
        .notify_app(method::INDEX_PROGRESS, Some(progress));
    cx.run_until_parked();
    assert!(harness.is_on_screen("folders-stopped", cx));
    harness.click("ask-about-the-library", cx);
    let asked = harness.takod.sent(method::ERROR_ASK).pop().unwrap();
    assert_eq!(asked["source"], json!({"kind": "index"}));
    assert_eq!(asked["shown"]["message"], "1 folder stopped");
    assert_eq!(
        asked["shown"]["output"],
        "/Users/example/specs: No space left on the disk."
    );
}

#[gpui::test]
fn a_folder_that_is_gone_says_so_even_behind_a_link(cx: &mut TestAppContext) {
    let disk = tempfile::tempdir().unwrap();
    let disk = fs::canonicalize(disk.path()).unwrap();
    fs::create_dir(disk.join("work")).unwrap();
    symlink(disk.join("work"), disk.join("link")).unwrap();
    let (written, real) = (disk.join("link/specs"), disk.join("work/specs"));
    let why = Some("The folder isn't there anymore.");
    let gone = root(real.to_str().unwrap(), "stopped", 0, why);
    let harness = open(takod_with(&[written.to_str().unwrap()], vec![gone]), cx);
    harness.click("ask-about-the-library", cx);
    let asked = harness.takod.sent(method::ERROR_ASK).pop().unwrap();
    assert_eq!(asked["shown"]["message"], "1 folder stopped");
    assert_eq!(
        asked["shown"]["output"],
        format!("{}: The folder isn't there anymore.", real.display())
    );
}

#[gpui::test]
fn a_search_shows_each_file_once_and_the_folders_come_back(cx: &mut TestAppContext) {
    let takod = takod_with(&[SPECS], vec![root(SPECS, "ready", 100, None)]);
    let (limits, retry) = (
        "/Users/example/specs/api/limits.md",
        "/Users/example/specs/retry.md",
    );
    let hits = json!({"hits": [hit(limits, 42), hit(limits, 7), hit(retry, 7)]});
    takod.set_reply(method::CODE_SEARCH, hits);
    let harness = open(takod, cx);
    search(&harness, "rate limit", cx);
    let asked = harness.takod.sent(method::CODE_SEARCH);
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0]["query"], "rate limit");
    assert!(harness.is_on_screen("library-file-1", cx));
    assert!(!harness.is_on_screen("library-file-2", cx));
    assert!(!harness.is_on_screen("library-folder-/Users/example/specs", cx));
    super::buttons::press(&harness, "cmd-a backspace", cx);
    assert!(harness.is_on_screen("library-folder-/Users/example/specs", cx));
}

#[gpui::test]
fn a_search_that_finds_nothing_and_one_that_fails(cx: &mut TestAppContext) {
    let takod = takod_with(&[SPECS], vec![root(SPECS, "indexing", 40, None)]);
    let harness = open(takod, cx);
    search(&harness, "kubernetes", cx);
    assert!(harness.is_on_screen("nothing-in-the-library", cx));
    harness.takod.fail_with(
        method::CODE_SEARCH,
        RpcError::internal("The search failed: SQLite: broken"),
    );
    search(&harness, " again", cx);
    assert!(harness.is_on_screen("library-search-failed", cx));
    harness.click("ask-about-the-library", cx);
    let asked = harness.takod.sent(method::ERROR_ASK).pop().unwrap();
    assert_eq!(asked["shown"]["message"], "The search failed");
}

#[gpui::test]
fn a_list_changed_in_the_file_shows(cx: &mut TestAppContext) {
    let harness = open(takod_with(&[SPECS], Vec::new()), cx);
    let settings = json!({"knowledge_library": [HANDBOOK]});
    harness
        .takod
        .set_settings_file(settings.as_object().cloned().unwrap());
    let changed = json!({"keys": [["knowledge_library"]]});
    harness
        .takod
        .notify_app(method::SETTINGS_CHANGED, Some(changed));
    cx.run_until_parked();
    assert!(harness.is_on_screen("library-folder-/Users/example/handbook", cx));
    assert!(!harness.is_on_screen("library-folder-/Users/example/specs", cx));
}

#[gpui::test]
fn the_settings_search_finds_the_section_by_its_name(cx: &mut TestAppContext) {
    let harness = open(takod_with(&[], Vec::new()), cx);
    harness.click(Section::General.id(), cx);
    harness.click("settings-search", cx);
    let mut window = VisualTestContext::from_window(harness.window(cx).into(), cx);
    window.simulate_input("library");
    cx.run_until_parked();
    assert!(!harness.is_on_screen("no-setting-matches", cx));
    harness.click(Section::KnowledgeLibrary.id(), cx);
    assert!(harness.is_on_screen("nothing-linked", cx));
}

fn takod_by_meaning(state: &str) -> Arc<FakeTakod> {
    let roots = vec![
        read_by_meaning(HANDBOOK, state),
        read_by_meaning(SPECS, "off"),
    ];
    let takod = takod_with(&[HANDBOOK, SPECS], roots);
    let settings = json!({
        "knowledge_library": [HANDBOOK, SPECS], "search_by_meaning": [HANDBOOK],
    });
    takod.set_settings_file(settings.as_object().cloned().unwrap());
    takod
}

#[gpui::test]
fn you_turn_search_by_meaning_on_and_off_for_a_folder(cx: &mut TestAppContext) {
    let harness = open(takod_by_meaning("ready"), cx);
    harness.click("turn-on-/Users/example/specs", cx);
    assert_eq!(
        saved_in(&harness, "search_by_meaning"),
        Some(json!([HANDBOOK, SPECS]))
    );
    harness.click("turn-off-/Users/example/handbook", cx);
    assert_eq!(
        saved_in(&harness, "search_by_meaning"),
        Some(json!([SPECS]))
    );
}

#[gpui::test]
fn without_the_model_you_can_try_again(cx: &mut TestAppContext) {
    let harness = open(takod_by_meaning("no_model"), cx);
    assert!(harness.is_on_screen("no-model", cx));
    harness.click("get-the-model", cx);
    let asked = harness.takod.sent(method::INDEX_READ_AGAIN);
    assert_eq!(asked, [json!({"root": HANDBOOK})]);
    harness.click("ask-about-the-model", cx);
    let asked = harness.takod.sent(method::ERROR_ASK).pop().unwrap();
    assert_eq!(asked["shown"]["message"], "tako couldn't get the model");
}

#[gpui::test]
fn progress_of_the_model_shows_as_it_comes(cx: &mut TestAppContext) {
    let harness = open(takod_by_meaning("waiting"), cx);
    let turn_off = "turn-off-/Users/example/handbook";
    assert!(!harness.is_on_screen(turn_off, cx));
    let progress = json!({
        "root": HANDBOOK, "files": 100, "total": 100, "state": "ready", "meaning": meaning("ready"),
    });
    harness
        .takod
        .notify_app(method::INDEX_PROGRESS, Some(progress));
    cx.run_until_parked();
    assert!(harness.is_on_screen(turn_off, cx));
}

#[gpui::test]
fn hits_by_meaning_come_after_the_hits_by_words(cx: &mut TestAppContext) {
    let takod = takod_by_meaning("ready");
    let mut by_meaning = hit("/Users/example/handbook/retry.md", 7);
    by_meaning["by_meaning"] = json!(true);
    let words = hit("/Users/example/handbook/limits.md", 42);
    let same_file = hit("/Users/example/handbook/retry.md", 3);
    takod.set_reply(
        method::CODE_SEARCH,
        json!({"hits": [words, same_file, by_meaning]}),
    );
    let harness = open(takod, cx);
    search(&harness, "slow", cx);
    assert!(harness.is_on_screen("found-by-meaning", cx));
    assert!(harness.is_on_screen("library-file-1", cx));
    assert!(!harness.is_on_screen("library-file-2", cx));
    let asked = harness.takod.sent(method::CODE_SEARCH);
    let ways: Vec<_> = asked.iter().map(|ask| ask["by_meaning"].clone()).collect();
    assert_eq!(ways, [json!(false), json!(true)]);
}

#[gpui::test]
fn with_it_off_everywhere_search_asks_only_for_words(cx: &mut TestAppContext) {
    let harness = open(takod_by_meaning("off"), cx);
    search(&harness, "slow", cx);
    let asked = harness.takod.sent(method::CODE_SEARCH);
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0]["by_meaning"], json!(false));
}
