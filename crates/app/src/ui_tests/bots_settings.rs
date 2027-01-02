use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use gpui::{TestAppContext, VisualTestContext, px, size};
use serde_json::{Value, json};
use tako_protocol::{RpcError, method};
use tako_testkit::FakeTakod;

use super::Harness;
use super::bots_page::{changed, last, open, watcher, watcher_id, with_bots};
use super::buttons::press;
use crate::bots_page::samples::{bot, list, with, with_fields};

const SYNC: &str = "github.com/acme/sync-service";
const SYNC_FILE: &str = "/Users/example/repos/sync-service/.tako/bots/pr-watcher.md";

fn settings_of(bot: Value, cx: &mut TestAppContext) -> Harness {
    settings_from(with_bots(vec![bot]), cx)
}

fn show_all_of_it(harness: &Harness, cx: &mut TestAppContext) {
    let window = VisualTestContext::from_window(harness.window(cx).into(), cx);
    window.simulate_resize(size(px(1440.), px(1600.)));
    cx.run_until_parked();
}

fn settings_from(takod: Arc<FakeTakod>, cx: &mut TestAppContext) -> Harness {
    let harness = open(takod, cx);
    show_all_of_it(&harness, cx);
    harness.click("tab-settings", cx);
    assert!(harness.is_on_screen("bot-settings", cx));
    harness
}

fn saved(harness: &Harness) -> (Value, Value) {
    let sent = last(harness, method::BOT_SAVE);
    assert_eq!(sent["bot"], watcher_id()["bot"]);
    (sent["hash"].clone(), sent["change"].clone())
}

fn in_a_repo() -> Value {
    with(
        bot(Some(SYNC), "pr-watcher", "Watch my open PRs."),
        json!({"path": SYNC_FILE}),
    )
}

fn server(name: &str) -> Value {
    json!({
        "name": name, "scope": "global", "file": "/Users/example/.tako/mcp.json",
        "transport": "http", "secrets": [], "sign_in": [], "error": null,
        "agents": [{"agent": "claude-code", "state": "sent", "reason": null}],
    })
}

fn with_servers(bot: Value) -> Arc<FakeTakod> {
    let takod = with_bots(vec![bot]);
    takod.set_reply(
        method::MCP_SERVER_LIST,
        json!({"servers": [server("sentry"), server("linear")], "found": [], "broken": []}),
    );
    takod
}

#[gpui::test]
fn a_picked_mode_goes_into_the_file_it_read(cx: &mut TestAppContext) {
    let harness = settings_of(watcher(), cx);
    harness.click("bot-mode-1", cx);
    assert_eq!(harness.calls_to(method::BOT_SAVE), 0);
    let after = with_fields(watcher(), json!({"mode": "accept_edits", "hash": "two"}));
    harness.takod.set_reply(method::BOT_LIST, list(vec![after]));
    harness.click("bot-mode-2", cx);
    assert_eq!(
        saved(&harness),
        (
            json!("one"),
            json!({"field": "mode", "value": "accept_edits"})
        )
    );
    harness.click("bot-mode-4", cx);
    assert_eq!(
        saved(&harness),
        (
            json!("two"),
            json!({"field": "mode", "value": "full_access"})
        )
    );
}

#[gpui::test]
fn a_bot_that_reads_strangers_cant_pick_the_last_two_modes(cx: &mut TestAppContext) {
    let harness = settings_of(
        with_fields(watcher(), json!({"reads_others": "its_trigger"})),
        cx,
    );
    for mode in ["bot-mode-3", "bot-mode-4"] {
        harness.click(mode, cx);
    }
    assert_eq!(harness.calls_to(method::BOT_SAVE), 0);
    assert!(harness.is_on_screen("bot-mode-3-cant-pick", cx));
    harness.click("bot-mode-0", cx);
    assert_eq!(saved(&harness).1["value"], "read_only");
}

#[gpui::test]
fn what_takod_refuses_shows_with_the_new_values(cx: &mut TestAppContext) {
    let harness = settings_of(watcher(), cx);
    harness.takod.fail_with(
        method::BOT_SAVE,
        RpcError::invalid_request("pr-watcher.md changed on disk."),
    );
    let lists = harness.calls_to(method::BOT_LIST);
    harness.click("bot-mode-2", cx);
    assert!(harness.is_on_screen("cant-save-it", cx));
    assert!(harness.calls_to(method::BOT_LIST) > lists);
    harness
        .takod
        .set_reply(method::BOT_SAVE, json!({"hash": "two"}));
    harness.click("bot-mode-2", cx);
    assert!(!harness.is_on_screen("cant-save-it", cx));
}

#[gpui::test]
fn a_rule_goes_with_its_button(cx: &mut TestAppContext) {
    let rules = json!({"permissions": {
        "allow": ["run(npm test *)", "edit(src/**)"], "ask": [], "deny": ["run(git push *)"],
    }});
    let harness = settings_of(with_fields(watcher(), rules), cx);
    harness.click("remove-rule-0", cx);
    assert_eq!(
        saved(&harness).1,
        json!({"field": "permissions", "value": {
            "allow": ["edit(src/**)"], "ask": [], "deny": ["run(git push *)"],
        }})
    );
    harness.click("your-other-rules", cx);
    assert!(harness.is_on_screen("settings-agents-and-models", cx));
}

fn loop_file(name: &str, entries: Value) -> Value {
    json!({"name": name, "place": {"source": "shipped"}, "content": {"loop": {
        "shown_name": null, "intent": null, "learning": "auto", "model": null, "entries": entries,
    }}})
}

#[gpui::test]
fn only_a_loop_that_a_bot_can_run_is_in_the_menu(cx: &mut TestAppContext) {
    let stage = json!({
        "kind": "stage", "name": "build", "arms": ["engineer"], "runs": "once", "model": null,
        "on_fail": null,
    });
    let takod = with_bots(vec![watcher()]);
    takod.set_reply(
        method::LOOP_LIST,
        json!({"files": [
            loop_file("feature", json!([stage, {"kind": "check_gate", "text": null}])),
            loop_file("debug", json!([stage])),
        ]}),
    );
    let harness = settings_from(takod, cx);
    harness.click("bot-loop", cx);
    for key in ["down", "enter"] {
        press(&harness, key, cx);
    }
    assert_eq!(
        saved(&harness).1,
        json!({"field": "loop", "value": "debug"})
    );
}

#[gpui::test]
fn where_its_report_goes_has_three_answers(cx: &mut TestAppContext) {
    let harness = settings_of(watcher(), cx);
    harness.click("bot-reports", cx);
    press(&harness, "down", cx);
    press(&harness, "enter", cx);
    assert_eq!(
        saved(&harness).1,
        json!({"field": "reports", "value": "notification"})
    );
    harness.click("bot-reports", cx);
    press(&harness, "escape", cx);
    assert_eq!(harness.calls_to(method::BOT_SAVE), 1);
}

#[gpui::test]
fn a_repo_bot_reads_only_what_is_in_its_repo(cx: &mut TestAppContext) {
    let harness = settings_of(in_a_repo(), cx);
    harness.click("add-files", cx);
    cx.simulate_path_prompt_response(|_| Some(vec![PathBuf::from("/Users/example/other")]));
    cx.run_until_parked();
    assert!(harness.is_on_screen("cant-save-it", cx));
    assert_eq!(harness.calls_to(method::BOT_SAVE), 0);
    harness.click("add-files", cx);
    let docs = "/Users/example/repos/sync-service/docs/runbooks";
    cx.simulate_path_prompt_response(move |_| Some(vec![PathBuf::from(docs)]));
    cx.run_until_parked();
    let change = last(&harness, method::BOT_SAVE)["change"].clone();
    assert_eq!(
        change,
        json!({"field": "knowledge", "value": {
            "library": true, "notes": false, "paths": ["docs/runbooks"],
        }})
    );
}

#[gpui::test]
fn what_it_reads_turns_on_and_off(cx: &mut TestAppContext) {
    let knows = json!({"knowledge": {"library": true, "notes": false, "paths": ["~/docs"]}});
    let harness = settings_of(with_fields(watcher(), knows), cx);
    harness.click("knows-notes", cx);
    assert_eq!(
        saved(&harness).1["value"],
        json!({"library": true, "notes": true, "paths": ["~/docs"]})
    );
    harness.click("stop-reading-0", cx);
    assert_eq!(saved(&harness).1["value"]["paths"], json!([]));
}

#[gpui::test]
fn a_server_needs_another_mode_than_full_access(cx: &mut TestAppContext) {
    let harness = settings_from(
        with_servers(with_fields(watcher(), json!({"mode": "full_access"}))),
        cx,
    );
    assert_eq!(last(&harness, method::MCP_SERVER_LIST), watcher_id());
    harness.click("server-sentry", cx);
    assert!(harness.is_on_screen("cant-save-it", cx));
    assert_eq!(harness.calls_to(method::BOT_SAVE), 0);
}

#[gpui::test]
fn a_server_goes_in_and_out_of_the_file(cx: &mut TestAppContext) {
    let harness = settings_from(with_servers(watcher()), cx);
    assert!(!harness.is_on_screen("reads-strangers", cx));
    let after = with_fields(watcher(), json!({"mcp": ["sentry"]}));
    harness.takod.set_reply(method::BOT_LIST, list(vec![after]));
    harness.click("server-sentry", cx);
    assert_eq!(
        saved(&harness).1,
        json!({"field": "mcp", "value": ["sentry"]})
    );
    assert!(harness.is_on_screen("reads-strangers", cx));
    harness.click("server-linear", cx);
    assert_eq!(saved(&harness).1["value"], json!(["sentry", "linear"]));
    harness.click("server-sentry", cx);
    assert_eq!(saved(&harness).1["value"], json!([]));
}

#[gpui::test]
fn a_bot_that_needs_a_server_goes_to_its_settings(cx: &mut TestAppContext) {
    let needs = with(
        with_fields(watcher(), json!({"mcp": ["linear"]})),
        json!({"missing_server": "linear"}),
    );
    let harness = open(with_bots(vec![needs]), cx);
    show_all_of_it(&harness, cx);
    harness.click("change-its-settings", cx);
    harness.click("server-linear", cx);
    assert_eq!(saved(&harness).1, json!({"field": "mcp", "value": []}));
}

#[gpui::test]
fn github_gets_a_new_secret_from_the_settings(cx: &mut TestAppContext) {
    let hooked = with(
        with_fields(
            watcher(),
            json!({"trigger": {"by": "webhook", "events": ["issues"]}}),
        ),
        json!({"webhook": {
            "url": "http://127.0.0.1:47130/github/8f2c", "secret": "bot-webhook-8f2c",
            "has_secret": true, "cant_listen": null, "reached": "2026-12-18T09:12:00Z",
        }}),
    );
    let harness = settings_of(hooked, cx);
    harness.click("show-the-steps", cx);
    assert!(harness.is_on_screen("webhook-steps", cx));
    assert_eq!(harness.calls_to(method::SECRET_SET), 0);
    harness.click("close-the-steps", cx);
    harness.click("another-secret", cx);
    assert_eq!(harness.calls_to(method::SECRET_SET), 1);
    assert!(harness.is_on_screen("new-secret", cx));
}

#[gpui::test]
fn a_face_is_one_click_from_the_menu_or_the_settings(cx: &mut TestAppContext) {
    let harness = open(with_bots(vec![watcher()]), cx);
    harness.click("bot-more", cx);
    harness.click("pick-its-face", cx);
    harness.click("face-cat", cx);
    assert_eq!(saved(&harness).1, json!({"field": "face", "value": "cat"}));
    assert!(!harness.is_on_screen("faces", cx));
    harness.click("tab-settings", cx);
    harness.click("pick-a-face", cx);
    press(&harness, "escape", cx);
    assert!(!harness.is_on_screen("faces", cx));
    assert_eq!(harness.calls_to(method::BOT_SAVE), 1);
}

fn upload(harness: &Harness, name: &str, content: &[u8], cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join(name);
    fs::write(&path, content).unwrap();
    harness.click("upload-a-face", cx);
    cx.simulate_path_prompt_response(move |_| Some(vec![path]));
    cx.run_until_parked();
}

#[gpui::test]
fn a_gif_becomes_a_picture_of_256_by_256(cx: &mut TestAppContext) {
    const GIF: &[u8] = b"GIF89a\x01\x00\x01\x00\x80\x00\x00\xff\x00\x00\x00\x00\x00\x2c\x00\x00\x00\x00\x01\x00\x01\x00\x00\x02\x02\x44\x01\x00\x3b";
    let harness = open(with_bots(vec![watcher()]), cx);
    harness.click("bot-more", cx);
    harness.click("pick-its-face", cx);
    upload(&harness, "notes.txt", b"not a picture", cx);
    assert!(harness.is_on_screen("cant-use-the-picture", cx));
    assert_eq!(harness.calls_to(method::BOT_SET_FACE), 0);
    upload(&harness, "cat.gif", GIF, cx);
    let sent = last(&harness, method::BOT_SET_FACE);
    assert_eq!(sent["hash"], "one");
    let picture = STANDARD.decode(sent["png"].as_str().unwrap()).unwrap();
    let side = |at: usize| u32::from_be_bytes(picture[at..at + 4].try_into().unwrap());
    assert_eq!((side(16), side(20)), (256, 256));
    assert!(!harness.is_on_screen("faces", cx));
}

#[gpui::test]
fn deleting_asks_first(cx: &mut TestAppContext) {
    let harness = open(with_bots(vec![watcher()]), cx);
    harness.click("bot-more", cx);
    harness.click("delete-the-bot", cx);
    harness.click("keep-the-bot", cx);
    assert_eq!(harness.calls_to(method::BOT_DELETE), 0);
    harness.click("bot-more", cx);
    harness.click("delete-the-bot", cx);
    harness.takod.set_reply(method::BOT_LIST, list(vec![]));
    harness.click("delete-for-good", cx);
    assert_eq!(last(&harness, method::BOT_DELETE), watcher_id());
    changed(&harness, vec![], cx);
    assert!(harness.is_on_screen("no-bots-yet", cx));
}
