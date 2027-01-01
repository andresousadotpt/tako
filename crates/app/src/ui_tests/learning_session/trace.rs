use std::fs;

use tako_protocol::task::Task;
use tako_protocol::trace::HowFound;
use tako_protocol::{RpcError, method};
use tako_testkit::{FIRST_CHANGE, GOAL, TempHome, TraceMoment, asks_after, sample_trace};

use super::*;
use crate::ui_tests::plan::{press, send_task};
use crate::ui_tests::side_pane::narrow::resize;

const TWO: [HowFound; 2] = [HowFound::AtOnce, HowFound::AtOnce];
const MERGE: &str = "map-file-5-Fog";
const QUESTION: &str = "What is a route?";

fn reader(worktree: &str) -> Value {
    let mut reader = listed_arm("reader-1", "claude-code", false);
    reader["worktree"] = json!(worktree);
    reader["repo"] = json!("github.com/example/sync-service");
    reader
}

fn takod_for(task: &Task) -> Arc<FakeTakod> {
    takod_with(task, vec![reader(WORKTREE)])
}

fn trace(moment: &TraceMoment, cx: &mut TestAppContext) -> Harness {
    open(takod_for(&sample_trace(moment)), cx)
}

fn go_to(harness: &Harness, moment: &TraceMoment, cx: &mut TestAppContext) {
    send_task(harness, &sample_trace(moment), cx);
}

fn says(text: &str) -> Value {
    said("agent_message_chunk", text)
}

fn said(kind: &str, text: &str) -> Value {
    json!({"sessionUpdate": kind, "content": {"type": "text", "text": text}})
}

fn editor_is_open(harness: &Harness, cx: &mut TestAppContext) -> bool {
    let window = harness.window(cx);
    window
        .update(cx, |workspace, _, cx| {
            let view = workspace.session_view().read(cx);
            view.editor().read(cx).is_open()
        })
        .unwrap()
}

#[gpui::test]
fn you_click_the_file_of_the_next_hop(cx: &mut TestAppContext) {
    let harness = trace(&asks_after(&TWO), cx);
    for shown in [
        "trace-goal",
        "hop-1",
        "hop-2",
        "next-hop",
        "map-picture",
        "next-hop-mark",
        "map-file-0-Traced",
        "map-file-1-Before",
        "step-Do it-Now",
    ] {
        assert!(harness.is_on_screen(shown, cx), "{shown}");
    }
    assert!(!harness.is_on_screen("covered-text", cx));
    assert!(!harness.is_on_screen("your-guess", cx));

    harness.click(MERGE, cx);
    assert!(harness.is_on_screen("map-file-card", cx));
    assert!(!harness.is_on_screen("next-hop-mark", cx));
    assert!(replies(&harness, method::TASK_TRACE).is_empty());
    harness.click("its-here", cx);
    let sent = harness.takod.sent(method::TASK_TRACE);
    assert_eq!(sent[0]["hop"], 2);
    assert_eq!(sent[0]["reply"], json!({"kind": "its_here", "file": 5}));
    assert!(!harness.is_on_screen("map-file-card", cx));

    go_to(&harness, &asks_after(&[HowFound::AtOnce; 3]), cx);
    assert!(harness.is_on_screen("map-file-5-Traced", cx));
}

#[gpui::test]
fn a_miss_and_a_hint_show_under_the_hops(cx: &mut TestAppContext) {
    let harness = trace(&asks_after(&TWO), cx);
    harness.click("trace-hint", cx);
    harness.click("trace-show-me", cx);
    assert_eq!(
        replies(&harness, method::TASK_TRACE),
        [json!({"kind": "hint"}), json!({"kind": "show_me"})]
    );
    assert!(!harness.is_on_screen("not-in-this-file", cx));
    let after_both = TraceMoment::Asks {
        found: TWO.to_vec(),
        hint: true,
        not_in: Some(2),
        about_your_guess: true,
    };
    go_to(&harness, &after_both, cx);
    for shown in ["not-in-this-file", "the-hint", "about-your-guess"] {
        assert!(harness.is_on_screen(shown, cx), "{shown}");
    }
    assert!(!harness.is_on_screen("trace-hint", cx));
}

#[gpui::test]
fn an_answer_that_cant_be_sent_says_why(cx: &mut TestAppContext) {
    let harness = trace(&asks_after(&TWO), cx);
    let no_space = RpcError::internal("No space left on device.");
    harness.takod.fail_with(method::TASK_TRACE, no_space);
    harness.click("trace-show-me", cx);
    assert!(harness.is_on_screen("learning-trouble", cx));
    harness.takod.answer_again(method::TASK_TRACE);
    harness.click("trace-show-me", cx);
    assert!(!harness.is_on_screen("learning-trouble", cx));
}

#[gpui::test]
fn what_you_type_is_an_answer_or_a_question_for_the_reader(cx: &mut TestAppContext) {
    let harness = trace(&asks_after(&TWO), cx);
    type_text(&harness, "services/merge.ts", cx);
    press(&harness, "enter", cx);
    let words = |text: &str| json!({"kind": "words", "text": text});
    let answer = words("services/merge.ts");
    assert_eq!(replies(&harness, method::TASK_TRACE), [answer]);
    assert!(harness.takod.sent(method::ARM_PROMPT).is_empty());

    let not_an_answer = json!({"is_an_answer": false});
    harness.takod.set_reply(method::TASK_TRACE, not_an_answer);
    type_text(&harness, QUESTION, cx);
    press(&harness, "enter", cx);
    assert_eq!(replies(&harness, method::TASK_TRACE)[1], words(QUESTION));
    let asked = harness.takod.sent(method::ARM_PROMPT);
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0]["prompt"], QUESTION);
}

#[gpui::test]
fn only_what_you_asked_the_reader_shows(cx: &mut TestAppContext) {
    let task = sample_trace(&asks_after(&TWO));
    let takod = takod_for(&task);
    let updates = [
        says("The write goes to merge() next."),
        said("user_message_chunk", QUESTION),
        says("An address that the server answers."),
    ];
    takod.set_reply(method::ARM_HISTORY, json!({"updates": updates}));
    let harness = open(takod, cx);
    assert!(!harness.is_on_screen("entry-0", cx));
    assert!(harness.is_on_screen("entry-1", cx));
    assert!(harness.is_on_screen("entry-2", cx));
    assert!(!harness.is_on_screen("covered-text", cx));
}

#[gpui::test]
fn esc_closes_the_file_first_and_then_skips_the_rest(cx: &mut TestAppContext) {
    let harness = trace(&asks_after(&TWO), cx);
    type_text(&harness, "cli", cx);
    press(&harness, "escape", cx);
    assert!(replies(&harness, method::TASK_TRACE).is_empty());
    for _ in 0..3 {
        press(&harness, "backspace", cx);
    }
    harness.click(MERGE, cx);
    press(&harness, "escape", cx);
    assert!(!harness.is_on_screen("map-file-card", cx));
    assert!(replies(&harness, method::TASK_TRACE).is_empty());
    press(&harness, "escape", cx);
    let skip = json!({"kind": "skip"});
    assert_eq!(replies(&harness, method::TASK_TRACE), [skip]);
}

#[gpui::test]
fn you_read_a_file_in_the_editor(cx: &mut TestAppContext) {
    let home = TempHome::new();
    let folder = home.path().join("sync-service");
    fs::create_dir_all(folder.join("lib")).unwrap();
    fs::write(folder.join("lib/net.ts"), "export {}\n").unwrap();
    let task = sample_trace(&asks_after(&TWO));
    let arms = vec![reader(folder.to_str().unwrap())];
    let harness = open(takod_with(&task, arms), cx);
    harness.click("map-file-2-Fog", cx);
    assert!(harness.is_on_screen("its-here", cx));
    assert!(!harness.is_on_screen("read-it", cx));

    harness.click("map-file-1-Before", cx);
    harness.click("read-it", cx);
    assert!(editor_is_open(&harness, cx));
    assert!(replies(&harness, method::TASK_TRACE).is_empty());
}

#[gpui::test]
fn after_the_last_hop_you_go_on(cx: &mut TestAppContext) {
    let harness = trace(&asks_after(&TWO), cx);
    let all = [
        HowFound::AtOnce,
        HowFound::AtOnce,
        HowFound::WithAHint,
        HowFound::Shown,
    ];
    go_to(&harness, &TraceMoment::Ended(all.to_vec()), cx);
    for shown in ["hop-4", "trace-ended", "after-the-trace"] {
        assert!(harness.is_on_screen(shown, cx), "{shown}");
    }
    assert!(!harness.is_on_screen("next-hop-mark", cx));
    harness.click("map-file-2-Fog", cx);
    assert!(!harness.is_on_screen("its-here", cx));
    press(&harness, "escape", cx);
    harness.click("trace-go-on", cx);
    let go_on = json!({"kind": "go_on"});
    assert_eq!(replies(&harness, method::TASK_TRACE), [go_on]);
}

#[gpui::test]
fn with_no_path_you_go_on(cx: &mut TestAppContext) {
    let harness = trace(&TraceMoment::Reads, cx);
    assert!(harness.is_on_screen("who-reads", cx));
    go_to(&harness, &TraceMoment::NoPath, cx);
    assert!(harness.is_on_screen("no-path", cx));
    assert!(!harness.is_on_screen("map-tab", cx));
    crate::ui_tests::buttons::press(&harness, "enter", cx);
    let go_on = json!({"kind": "go_on"});
    assert_eq!(replies(&harness, method::TASK_TRACE), [go_on]);
}

#[gpui::test]
fn the_first_change_waits_in_a_new_session(cx: &mut TestAppContext) {
    let harness = trace(&TraceMoment::Done, cx);
    assert!(harness.is_on_screen("learning-is-done", cx));
    harness.click("start-the-change", cx);
    let window = harness.window(cx);
    let typed = window
        .update(cx, |workspace, _, cx| {
            workspace.new_session_view().read(cx).typed(cx)
        })
        .unwrap();
    assert_eq!(typed, FIRST_CHANGE);
    assert_ne!(typed, GOAL);
    assert!(harness.takod.sent(method::ARM_START).is_empty());
}

#[gpui::test]
fn in_a_narrow_window_the_map_is_a_list(cx: &mut TestAppContext) {
    let harness = trace(&asks_after(&TWO), cx);
    resize(&harness, 900., cx);
    assert!(harness.is_on_screen("next-hop", cx));
    harness.click("map-tab", cx);
    assert!(harness.is_on_screen("map-list", cx));
    assert!(!harness.is_on_screen("map-picture", cx));
    harness.click(MERGE, cx);
    harness.click("its-here", cx);
    let here = json!({"kind": "its_here", "file": 5});
    assert_eq!(replies(&harness, method::TASK_TRACE), [here]);
    assert!(harness.is_on_screen("next-hop", cx));
}
