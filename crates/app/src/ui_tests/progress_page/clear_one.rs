use std::fs;
use std::path::Path;

use gpui::{TestAppContext, VisualTestContext, px, size};
use serde_json::{Value, json};
use tako_protocol::types::SessionId;
use tako_protocol::{RpcError, code, method};
use tako_testkit::FakeTakod;
use tempfile::TempDir;

use super::super::buttons::press;
use super::super::{Harness, api_session, listed_arm, session};
use super::{API, month};
use crate::pages::Page;
use crate::workspace::Selection;

const FILE: &str = "src/cache.ts";

struct Setup {
    harness: Harness,
    repo: TempDir,
}

fn skip(files: &[&str]) -> Value {
    json!({
        "debt": "one", "question": "guess", "at": "2026-12-20T10:00:00Z", "repo": API,
        "files": files, "concepts": [], "session": "own", "how": "peeked",
    })
}

fn black_box() -> Value {
    json!({
        "repo": API, "path": FILE, "times": 3, "since": "2026-12-20T10:00:00Z",
        "session": "own", "learning_off": false,
    })
}

fn debt(black_boxes: &[Value], skipped: &[Value]) -> Value {
    json!({"black_boxes": black_boxes, "skipped": skipped})
}

fn story(paths: &[&str], worktree: &Path) -> Value {
    json!({
        "why": [], "side_effects": [], "revision": 1,
        "main": [{"repo": API, "worktree": worktree, "what": null, "paths": paths}],
    })
}

fn setup(sessions: &[&str], ledger: &Value, cx: &mut TestAppContext) -> Setup {
    let repo = tempfile::tempdir().unwrap();
    fs::create_dir(repo.path().join("src")).unwrap();
    let folder = repo.path().to_str().unwrap();
    let takod = FakeTakod::new();
    takod.set_sessions(sessions.iter().map(|id| session(id, folder)).collect());
    let listed = json!([
        {"repo": "github.com/acme/web", "folders": ["/Users/example/repos/web"]},
        {"repo": API, "folders": [folder]},
    ]);
    takod.set_reply(method::REPO_LIST, json!({"repos": listed}));
    takod.set_reply(method::PROGRESS_MONTH, month());
    takod.set_reply(method::LEARNER_DEBT, ledger.clone());
    takod.set_reply(method::STORY_GET, story(&[], repo.path()));
    let mut opened = api_session(vec![listed_arm("writer-1", "claude-code", false)]);
    opened["session"] = json!(sessions.last().unwrap_or(&"none"));
    opened["folders"] = json!([folder]);
    takod.set_reply(method::SESSION_GET, opened);
    let harness = Harness::start_with(cx, takod, true);
    let window = harness.window(cx).into();
    VisualTestContext::from_window(window, cx).simulate_resize(size(px(1_440.), px(900.)));
    harness.click("page-progress", cx);
    Setup { harness, repo }
}

impl Setup {
    fn write_the_file(&self) {
        fs::write(self.repo.path().join(FILE), "keep(answer)\n").unwrap();
    }

    fn start(&self, cx: &mut TestAppContext) {
        self.harness.click("start-clearing", cx);
        cx.run_until_parked();
    }

    fn answers(&self, reply: Value) {
        self.harness.takod.set_reply(method::LEARNER_CLEAR, reply);
    }

    fn explain(&self, text: &str, cx: &mut TestAppContext) {
        let window = self.harness.window(cx);
        cx.simulate_input(window.into(), text);
        press(&self.harness, "enter", cx);
    }

    fn sent(&self) -> Vec<Value> {
        self.harness.takod.sent(method::LEARNER_CLEAR)
    }
}

fn own() -> Selection {
    Selection::Session(SessionId("own".to_string()))
}

fn asked(cx: &mut TestAppContext) -> Setup {
    let setup = setup(&["own"], &debt(&[], &[skip(&[FILE])]), cx);
    setup.write_the_file();
    setup.start(cx);
    setup
}

#[gpui::test]
fn start_opens_the_change_in_the_session_it_came_from(cx: &mut TestAppContext) {
    let setup = setup(&["newest", "own"], &debt(&[], &[skip(&[FILE])]), cx);
    let changed = story(&[FILE], setup.repo.path());
    setup.harness.takod.set_reply(method::STORY_GET, changed);
    setup.start(cx);
    assert_eq!(setup.harness.selection(cx), own());
    assert!(!setup.harness.is_on_screen("editor", cx));
    assert!(setup.harness.is_on_screen("clear-card", cx));
}

#[gpui::test]
fn start_opens_the_file_when_the_change_is_gone(cx: &mut TestAppContext) {
    let setup = asked(cx);
    assert_eq!(setup.harness.selection(cx), own());
    assert!(setup.harness.is_on_screen("editor", cx));
    assert!(setup.harness.is_on_screen("clear-card", cx));
}

#[gpui::test]
fn a_black_box_opens_with_no_card(cx: &mut TestAppContext) {
    let setup = setup(&["newest"], &debt(&[black_box()], &[]), cx);
    setup.write_the_file();
    setup.start(cx);
    let newest = Selection::Session(SessionId("newest".to_string()));
    assert_eq!(setup.harness.selection(cx), newest);
    assert!(setup.harness.is_on_screen("editor", cx));
    assert!(!setup.harness.is_on_screen("clear-card", cx));
}

#[gpui::test]
fn with_no_session_start_picks_the_repos_folder(cx: &mut TestAppContext) {
    let setup = setup(&[], &debt(&[], &[skip(&[FILE])]), cx);
    setup.write_the_file();
    setup.start(cx);
    assert_eq!(setup.harness.selection(cx), Selection::Home);
    let folders = setup.harness.window(cx).read_with(cx, |workspace, cx| {
        let view = workspace.new_session_view().read(cx);
        view.folder_names_and_branches()
    });
    let repo = setup.repo.path().file_name().unwrap().to_str().unwrap();
    assert_eq!(folders.unwrap(), [(repo.to_string(), None)]);
}

#[gpui::test]
fn code_that_is_gone_stays_on_the_page(cx: &mut TestAppContext) {
    let setup = setup(&["own"], &debt(&[], &[skip(&[FILE])]), cx);
    setup.start(cx);
    let page = Selection::Page(Page::Progress);
    assert_eq!(setup.harness.selection(cx), page);
    assert!(setup.harness.is_on_screen("ledger-row-0", cx));
    assert!(!setup.harness.is_on_screen("clear-one", cx));
}

#[gpui::test]
fn a_right_answer_clears_it_and_leads_back(cx: &mut TestAppContext) {
    let setup = asked(cx);
    setup.answers(json!({"kind": "right", "why": "It keeps one answer for all tabs."}));
    setup.explain("  It keeps the last answer. ", cx);
    let sent = setup.sent();
    assert_eq!(sent[0]["debt"], "one");
    assert_eq!(sent[0]["text"], "It keeps the last answer.");
    assert_eq!(sent[0]["is_second"], false);
    assert!(!setup.harness.is_on_screen("clear-card", cx));
    assert!(setup.harness.is_on_screen("clear-ended", cx));
    let nothing = debt(&[], &[]);
    setup.harness.takod.set_reply(method::LEARNER_DEBT, nothing);
    setup.harness.click("back-to-progress", cx);
    let page = Selection::Page(Page::Progress);
    assert_eq!(setup.harness.selection(cx), page);
    assert!(setup.harness.is_on_screen("ledger-row-0", cx));
    assert!(!setup.harness.is_on_screen("clear-one", cx));
}

#[gpui::test]
fn after_a_second_gap_it_stays_in_the_ledger(cx: &mut TestAppContext) {
    let setup = asked(cx);
    setup.answers(json!({"kind": "gap", "gap": "Why does it keep it by tab?"}));
    setup.explain("It keeps the last answer", cx);
    assert!(setup.harness.is_on_screen("clear-gap", cx));
    setup.explain(", for each tab", cx);
    let sent = setup.sent();
    assert_eq!(sent[1]["text"], "It keeps the last answer, for each tab");
    assert_eq!(sent[1]["is_second"], true);
    assert!(!setup.harness.is_on_screen("clear-card", cx));
    assert!(setup.harness.is_on_screen("clear-ended", cx));
}

#[gpui::test]
fn your_words_stay_when_nobody_checks_or_saves_them(cx: &mut TestAppContext) {
    let setup = asked(cx);
    setup.answers(json!({"kind": "not_checked", "why": "no_agent_is_ready"}));
    setup.explain("It keeps the last answer", cx);
    assert!(setup.harness.is_on_screen("clear-not-checked", cx));
    let error = RpcError::new(code::INTERNAL_ERROR, "No space left on device");
    setup.harness.takod.fail_with(method::LEARNER_CLEAR, error);
    setup.harness.click("clear-check", cx);
    assert!(setup.harness.is_on_screen("clear-not-saved", cx));
    let sent = setup.sent();
    assert_eq!(sent[1]["text"], sent[0]["text"]);
    assert_eq!(sent[1]["is_second"], false);
}

#[gpui::test]
fn esc_and_not_now_close_the_card(cx: &mut TestAppContext) {
    let setup = asked(cx);
    press(&setup.harness, "escape", cx);
    assert!(!setup.harness.is_on_screen("clear-card", cx));
    setup.harness.click("page-progress", cx);
    setup.start(cx);
    setup.harness.click("clear-check", cx);
    assert!(setup.sent().is_empty());
    setup.harness.click("clear-not-now", cx);
    assert!(!setup.harness.is_on_screen("clear-card", cx));
}

#[gpui::test]
fn the_card_goes_when_you_leave_the_session(cx: &mut TestAppContext) {
    let setup = asked(cx);
    setup.harness.click("page-notes", cx);
    setup.harness.click("session-own", cx);
    assert!(!setup.harness.is_on_screen("clear-card", cx));
}

#[gpui::test]
fn in_one_column_the_card_is_under_the_code(cx: &mut TestAppContext) {
    let setup = setup(&["own"], &debt(&[], &[skip(&[FILE])]), cx);
    setup.write_the_file();
    let window = setup.harness.window(cx).into();
    VisualTestContext::from_window(window, cx).simulate_resize(size(px(900.), px(900.)));
    cx.run_until_parked();
    setup.start(cx);
    assert!(setup.harness.is_on_screen("editor", cx));
    assert!(setup.harness.is_on_screen("clear-card", cx));
}
