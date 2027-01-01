use std::sync::Arc;

use gpui::TestAppContext;
use serde_json::{Value, json};
use tako_protocol::RpcError;
use tako_protocol::method;
use tako_testkit::FakeTakod;

use super::super::{API_FOLDER, Harness, WEB_FOLDER, api_session, ready_agent, session};
use super::{
    TASK, headings, hints, is_open, notes, press, read_palette, selected, started_arms, titles,
    type_text,
};
use crate::palette::rows::{Note, Pick};

const URGENT_ROW: &str = "Same task, urgent: just fix it, learn later";

fn file(name: &str, intent: Option<&str>, place: Value) -> Value {
    json!({
        "name": name, "place": place,
        "content": {"loop": {
            "shown_name": null, "intent": intent, "learning": "auto", "model": null,
            "entries": [{
                "kind": "stage", "name": "read", "arms": ["reader"], "runs": "once",
                "model": null, "on_fail": null,
            }],
        }},
    })
}

fn loops(runs_by_default: Option<&str>) -> Value {
    let shipped = |name| file(name, Some(name), json!({"source": "shipped"}));
    let of_web = json!({"source": "repo", "folder": WEB_FOLDER, "path": "/x.yaml"});
    json!({
        "files": [
            shipped("feature"), shipped("debug"), shipped("urgent"),
            file("careful", None, of_web),
        ],
        "runs_by_default": runs_by_default,
    })
}

fn takod_with(loops: Value) -> Arc<FakeTakod> {
    let takod = FakeTakod::new();
    takod.set_sessions(vec![session("web", WEB_FOLDER), session("api", API_FOLDER)]);
    let repo = |name: &str, folder: &str| json!({"repo": name, "folders": [folder]});
    let repos = [
        repo("example.com/api", API_FOLDER),
        repo("example.com/web", WEB_FOLDER),
    ];
    takod.set_reply(method::REPO_LIST, json!({"repos": repos}));
    takod.set_reply(method::LOOP_LIST, loops);
    let agents = json!({"agents": [ready_agent("claude-code")]});
    takod.set_reply(method::AGENT_LIST, agents);
    takod
}

fn open(takod: Arc<FakeTakod>, cx: &mut TestAppContext) -> Harness {
    let harness = Harness::start_with(cx, takod, true);
    press(&harness, "cmd-k", cx);
    harness
}

fn open_with(text: &str, cx: &mut TestAppContext) -> Harness {
    let harness = open(takod_with(loops(None)), cx);
    type_text(&harness, text, cx);
    harness
}

fn query(harness: &Harness, cx: &mut TestAppContext) -> String {
    read_palette(harness, cx, |palette, cx| palette.query(cx))
}

fn tab_hint(harness: &Harness, cx: &mut TestAppContext) -> Option<&'static str> {
    read_palette(harness, cx, |palette, _| palette.tab_hint())
}

fn chip(harness: &Harness, cx: &mut TestAppContext) -> Option<String> {
    read_palette(harness, cx, |palette, _| {
        match &palette.selected_row()?.pick {
            Pick::NewSession(task) => task.runs.on_the_chip().map(str::to_string),
            _ => None,
        }
    })
}

fn prompt_sent(harness: &Harness) -> Value {
    let started = started_arms(harness);
    assert_eq!(started.len(), 1, "one arm starts");
    started[0]["prompt"].clone()
}

fn show_the_opened_session(harness: &Harness) {
    let mut opened = api_session(vec![]);
    opened["session"] = json!("opened-3");
    harness.takod.set_reply(method::SESSION_GET, opened);
}

#[gpui::test]
fn a_slash_lists_only_your_loops(cx: &mut TestAppContext) {
    let harness = open_with("/", cx);
    assert_eq!(headings(&harness, cx), ["Loops"]);
    assert_eq!(
        titles(&harness, cx),
        ["/feature", "/debug", "/urgent", "/careful"]
    );
    assert_eq!(selected(&harness, cx).as_deref(), Some("/feature"));
    assert_eq!(hints(&harness, cx), ["↑↓ move", "↵ pick"]);
    assert_eq!(tab_hint(&harness, cx), None);
    let asked = harness.takod.sent(method::LOOP_LIST);
    assert_eq!(asked, [json!({"folders": [WEB_FOLDER]})]);
    assert_eq!(harness.calls_to(method::FILE_FIND), 0);
}

#[gpui::test]
fn enter_puts_the_loop_in_the_field_and_you_go_on_typing(cx: &mut TestAppContext) {
    let harness = open_with("/de", cx);
    assert_eq!(titles(&harness, cx), ["/debug"]);
    press(&harness, "enter", cx);
    assert_eq!(query(&harness, cx), "/debug ");
    assert_eq!(titles(&harness, cx), ["/debug"]);
    assert_eq!(hints(&harness, cx), ["Type what to do"]);
    press(&harness, "enter", cx);
    assert_eq!(query(&harness, cx), "/debug ");
    type_text(&harness, TASK, cx);
    assert_eq!(query(&harness, cx), format!("/debug {TASK}"));
    let new_session = format!("New session: “{TASK}”");
    assert_eq!(titles(&harness, cx), [new_session.as_str(), URGENT_ROW]);
    assert_eq!(chip(&harness, cx).as_deref(), Some("debug"));
    assert!(harness.is_on_screen("palette-task-loop", cx));
}

#[gpui::test]
fn enter_starts_the_task_in_its_loop(cx: &mut TestAppContext) {
    let harness = open_with("/debug It crashes", cx);
    show_the_opened_session(&harness);
    press(&harness, "enter", cx);
    assert!(!is_open(&harness, cx));
    assert_eq!(prompt_sent(&harness), "/debug It crashes");
}

#[gpui::test]
fn cmd_enter_starts_the_same_task_as_urgent(cx: &mut TestAppContext) {
    let harness = open_with("/debug It crashes", cx);
    show_the_opened_session(&harness);
    press(&harness, "cmd-enter", cx);
    assert!(!is_open(&harness, cx));
    assert_eq!(prompt_sent(&harness), "/urgent It crashes");
}

#[gpui::test]
fn an_urgent_task_has_no_second_urgent_row(cx: &mut TestAppContext) {
    let harness = open_with("/urgent It crashes", cx);
    assert_eq!(titles(&harness, cx), ["New session: “It crashes”"]);
    press(&harness, "cmd-enter", cx);
    assert!(is_open(&harness, cx));
}

#[gpui::test]
fn a_task_shows_your_default_loop_and_nothing_with_auto(cx: &mut TestAppContext) {
    let harness = open_with(TASK, cx);
    assert_eq!(chip(&harness, cx), None);
    assert!(!harness.is_on_screen("palette-task-loop", cx));
    press(&harness, "cmd-k", cx);
    harness
        .takod
        .set_reply(method::LOOP_LIST, loops(Some("careful")));
    press(&harness, "cmd-k", cx);
    type_text(&harness, TASK, cx);
    assert_eq!(chip(&harness, cx).as_deref(), Some("careful"));
}

#[gpui::test]
fn tab_picks_the_loop_and_then_the_folder(cx: &mut TestAppContext) {
    let harness = open_with(TASK, cx);
    assert_eq!(tab_hint(&harness, cx), Some("Tab change loop"));
    press(&harness, "tab", cx);
    assert_eq!(headings(&harness, cx), [format!("Loop for “{TASK}”")]);
    assert_eq!(selected(&harness, cx).as_deref(), Some("Auto"));
    assert!(harness.is_on_screen("palette-loop-runs-now", cx));
    assert_eq!(hints(&harness, cx), ["↑↓ move", "↵ pick", "Esc back"]);
    assert_eq!(tab_hint(&harness, cx), Some("Tab change folder"));
    press(&harness, "tab", cx);
    assert_eq!(headings(&harness, cx), [format!("Folder for “{TASK}”")]);
    assert_eq!(tab_hint(&harness, cx), None);
    press(&harness, "escape", cx);
    assert_eq!(query(&harness, cx), TASK);
}

#[gpui::test]
fn the_loop_you_pick_goes_in_front_of_your_text(cx: &mut TestAppContext) {
    let harness = open_with(TASK, cx);
    press(&harness, "tab", cx);
    type_text(&harness, "deb", cx);
    press(&harness, "enter", cx);
    assert_eq!(query(&harness, cx), format!("/debug {TASK}"));
    assert_eq!(chip(&harness, cx).as_deref(), Some("debug"));
    press(&harness, "tab", cx);
    assert_eq!(selected(&harness, cx).as_deref(), Some("/debug"));
    type_text(&harness, "auto", cx);
    press(&harness, "enter", cx);
    assert_eq!(query(&harness, cx), TASK);
    type_text(&harness, "!", cx);
    assert_eq!(query(&harness, cx), format!("{TASK}!"));
}

#[gpui::test]
fn a_filter_with_no_match_says_so(cx: &mut TestAppContext) {
    let harness = open_with(TASK, cx);
    press(&harness, "tab", cx);
    type_text(&harness, "zzz", cx);
    let note = Note::Info("No loop matches “zzz”".to_string());
    assert_eq!(notes(&harness, cx), [note]);
    assert_eq!(hints(&harness, cx), ["Esc back"]);
}

#[gpui::test]
fn a_name_no_loop_has_starts_a_session_with_the_whole_text(cx: &mut TestAppContext) {
    let harness = open_with("/nope", cx);
    let note = Note::Info("No loop is named “nope”.".to_string());
    assert_eq!(notes(&harness, cx), std::slice::from_ref(&note));
    assert!(titles(&harness, cx).is_empty());
    assert!(hints(&harness, cx).is_empty());
    type_text(&harness, " login fails", cx);
    assert_eq!(headings(&harness, cx), ["Loops", "New session"]);
    assert_eq!(notes(&harness, cx), [note]);
    assert_eq!(titles(&harness, cx), ["New session: “/nope login fails”"]);
    assert_eq!(chip(&harness, cx), None);
}

#[gpui::test]
fn loops_that_cant_be_read_say_why_and_tab_changes_the_folder(cx: &mut TestAppContext) {
    let takod = takod_with(loops(None));
    takod.fail_with(method::LOOP_LIST, RpcError::internal("The disk is full."));
    let harness = open(takod, cx);
    type_text(&harness, "/", cx);
    let shown = notes(&harness, cx);
    let [Note::Error(why)] = shown.as_slice() else {
        panic!("no error: {shown:?}");
    };
    assert!(why.starts_with("tako can't read your loops: "), "{why}");
    press(&harness, "escape", cx);
    type_text(&harness, TASK, cx);
    press(&harness, "tab", cx);
    assert_eq!(headings(&harness, cx), [format!("Folder for “{TASK}”")]);
}

#[gpui::test]
fn a_loop_file_that_changes_shows_at_once(cx: &mut TestAppContext) {
    let harness = open_with("/", cx);
    let only_debug = json!({"files": [
        file("debug", Some("debug"), json!({"source": "shipped"})),
    ]});
    harness.takod.set_reply(method::LOOP_LIST, only_debug);
    harness.takod.notify_app(method::LOOP_CHANGED, None);
    cx.run_until_parked();
    assert_eq!(titles(&harness, cx), ["/debug"]);
}

#[gpui::test]
fn the_learning_loop_needs_no_task(cx: &mut TestAppContext) {
    let mut listed = loops(None);
    let learning = file("learning", Some("learning"), json!({"source": "shipped"}));
    listed["files"].as_array_mut().unwrap().push(learning);
    let harness = open(takod_with(listed), cx);
    show_the_opened_session(&harness);
    type_text(&harness, "/learn", cx);
    press(&harness, "enter", cx);
    assert_eq!(query(&harness, cx), "/learning ");
    assert_eq!(titles(&harness, cx), ["New session: “/learning”"]);
    assert_eq!(hints(&harness, cx), ["↑↓ move", "↵ start"]);
    assert_eq!(tab_hint(&harness, cx), None);
    press(&harness, "enter", cx);
    assert!(!is_open(&harness, cx));
    assert!(harness.is_on_screen("pick-a-topic", cx));
    assert!(started_arms(&harness).is_empty());
}
