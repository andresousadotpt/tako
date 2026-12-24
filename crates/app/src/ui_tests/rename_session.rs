use std::sync::Arc;

use gpui::TestAppContext;
use serde_json::{Value, json};
use tako_protocol::types::{GivenTitle, SessionSummary, SessionTitle, TitleFrom};
use tako_protocol::{RpcError, method};
use tako_testkit::FakeTakod;

use super::{API_FOLDER, Harness, WEB_FOLDER, session};
use crate::shell;
use crate::workspace::Selection;

const PROMPT: &str = "Add retry to sync client";

fn titled(yours: Option<&str>, from: TitleFrom) -> SessionSummary {
    SessionSummary {
        title: SessionTitle {
            yours: yours.map(str::to_string),
            given: Some(GivenTitle {
                text: PROMPT.to_string(),
                from,
            }),
        },
        ..session("api", API_FOLDER)
    }
}

fn info(title: SessionTitle) -> Value {
    json!({
        "session": "api",
        "title": title,
        "folders": [API_FOLDER],
        "repos": [],
        "mode": "ask",
        "model": null,
        "arms": [],
    })
}

fn start_with(summary: SessionSummary, cx: &mut TestAppContext) -> Harness {
    let takod: Arc<FakeTakod> = FakeTakod::new();
    takod.set_reply(method::SESSION_GET, info(summary.title.clone()));
    takod.set_sessions(vec![summary, session("web", WEB_FOLDER)]);
    Harness::start_with(cx, takod, true)
}

fn renaming(cx: &mut TestAppContext) -> Harness {
    let harness = start_with(titled(None, TitleFrom::Prompt), cx);
    harness.open_the_field(cx);
    harness
}

impl Harness {
    fn open_the_field(&self, cx: &mut TestAppContext) {
        self.right_click("session-api", cx);
        self.click("rename-session", cx);
    }

    fn type_title(&self, title: &str, cx: &mut TestAppContext) {
        let window = self.window(cx);
        cx.simulate_input(window.into(), title);
        cx.run_until_parked();
    }

    fn has_the_field(&self, cx: &mut TestAppContext) -> bool {
        self.is_on_screen("session-title-field", cx)
    }

    fn renames_sent(&self) -> Vec<Value> {
        self.takod.sent(method::SESSION_RENAME)
    }
}

#[gpui::test]
fn what_you_type_replaces_the_title_and_enter_saves_it(cx: &mut TestAppContext) {
    let harness = renaming(cx);
    assert!(harness.has_the_field(cx));
    assert!(harness.is_on_screen("↵ save", cx));
    harness.type_title("Retry sync writes", cx);
    harness.press_keys("enter", cx);
    let sent = json!({"session": "api", "title": "Retry sync writes"});
    assert_eq!(harness.renames_sent(), [sent]);
    assert!(!harness.has_the_field(cx));
}

#[gpui::test]
fn an_empty_field_offers_your_prompt(cx: &mut TestAppContext) {
    let summary = titled(Some("Retry"), TitleFrom::Prompt);
    let harness = start_with(summary, cx);
    harness.open_the_field(cx);
    harness.press_keys("backspace", cx);
    assert!(harness.is_on_screen("↵ use your prompt", cx));
    harness.press_keys("enter", cx);
    let sent = json!({"session": "api", "title": ""});
    assert_eq!(harness.renames_sent(), [sent]);
}

#[gpui::test]
fn an_empty_field_doesnt_promise_a_prompt_that_isnt_yours(cx: &mut TestAppContext) {
    let harness = start_with(titled(None, TitleFrom::Error), cx);
    harness.open_the_field(cx);
    harness.press_keys("backspace", cx);
    assert!(harness.is_on_screen("↵ save", cx));
    assert!(!harness.is_on_screen("↵ use your prompt", cx));
}

#[gpui::test]
fn escape_and_a_title_that_stays_the_same_send_nothing(cx: &mut TestAppContext) {
    let harness = renaming(cx);
    harness.type_title("Retry", cx);
    harness.press_keys("escape", cx);
    assert!(!harness.has_the_field(cx));
    assert_eq!(harness.renames_sent(), Vec::<Value>::new());
    harness.open_the_field(cx);
    harness.press_keys("enter", cx);
    assert!(!harness.has_the_field(cx));
    assert_eq!(harness.renames_sent(), Vec::<Value>::new());
}

#[gpui::test]
fn a_title_that_isnt_saved_stays_in_the_field(cx: &mut TestAppContext) {
    let harness = renaming(cx);
    let full = RpcError::internal("No space left on device".to_string());
    harness.takod.fail_with(method::SESSION_RENAME, full);
    harness.type_title("Retry", cx);
    harness.press_keys("enter", cx);
    assert!(harness.is_on_screen("session-title-trouble", cx));
    assert!(harness.is_on_screen("↵ try again", cx));
    harness.takod.set_reply(method::SESSION_RENAME, json!({}));
    harness.press_keys("enter", cx);
    assert!(!harness.has_the_field(cx));
    let sent = json!({"session": "api", "title": "Retry"});
    assert_eq!(harness.renames_sent(), [sent.clone(), sent]);
}

#[gpui::test]
fn a_click_elsewhere_keeps_only_a_title_you_changed(cx: &mut TestAppContext) {
    let harness = renaming(cx);
    harness.click("session-search", cx);
    assert!(!harness.has_the_field(cx));
    harness.open_the_field(cx);
    harness.type_title("Retry", cx);
    harness.click("session-search", cx);
    assert!(harness.has_the_field(cx));
    assert!(harness.renames_sent().is_empty());
}

#[gpui::test]
fn the_field_closes_when_its_session_is_gone(cx: &mut TestAppContext) {
    let harness = renaming(cx);
    harness.type_title("Retry", cx);
    harness.takod.set_sessions(vec![session("web", WEB_FOLDER)]);
    cx.update(|cx| {
        let connection = shell::connection(cx);
        connection.update(cx, |connection, cx| connection.refresh(cx).detach())
    });
    cx.run_until_parked();
    assert!(!harness.has_the_field(cx));
}

#[gpui::test]
fn a_new_title_from_takod_shows_and_the_search_finds_it(cx: &mut TestAppContext) {
    let harness = start_with(session("api", API_FOLDER), cx);
    let title = titled(None, TitleFrom::Prompt).title;
    harness
        .takod
        .notify_app(method::SESSION_CHANGED, Some(info(title)));
    cx.run_until_parked();
    harness.click("session-search", cx);
    harness.type_title("add retry", cx);
    assert!(harness.is_on_screen("session-api", cx));
    assert!(!harness.is_on_screen("session-web", cx));
}

#[gpui::test]
fn the_search_still_finds_a_session_by_its_folder(cx: &mut TestAppContext) {
    let harness = start_with(titled(None, TitleFrom::Prompt), cx);
    harness.click("session-search", cx);
    harness.type_title("api", cx);
    assert!(harness.is_on_screen("session-api", cx));
}

#[gpui::test]
fn rename_works_while_an_arm_does(cx: &mut TestAppContext) {
    let harness = start_with(titled(None, TitleFrom::Prompt), cx);
    let mut busy = info(titled(None, TitleFrom::Prompt).title);
    busy["arms"] = json!([super::listed_arm("codex-1", "codex", true)]);
    harness.takod.set_reply(method::SESSION_GET, busy);
    harness.right_click("session-api", cx);
    assert!(harness.is_on_screen("delete-session-busy", cx));
    harness.click("rename-session", cx);
    assert!(harness.has_the_field(cx));
    assert_eq!(harness.selection(cx), Selection::Home);
    assert!(harness.takod.sent(method::SESSION_DELETE).is_empty());
    assert!(!harness.is_on_screen("session-menu", cx));
}
