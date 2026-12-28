use gpui::{TestAppContext, VisualTestContext};
use serde_json::{Value, json};
use tako_protocol::guess::{AnswerWith, Guess, GuessState};
use tako_protocol::method;
use tako_protocol::task::{LoopRunState, Task};
use tako_testkit::{sample_debug_loop, sample_evidence};

use crate::ui_tests::Harness;
use crate::ui_tests::listed_arm;
use crate::ui_tests::plan::{open_task, send_task};

fn arms() -> Vec<Value> {
    vec![listed_arm("tester-1", "claude-code", true)]
}

fn guessing(mut task: Task) -> Task {
    task.guess = Some(Guess {
        question: "What do you think the cause is?".to_string(),
        answer_with: AnswerWith::Words,
        state: GuessState::Open,
        seconds: 0,
        arms_before: Vec::new(),
        found_by: Some("Tester".to_string()),
    });
    task
}

fn top_of(part: &'static str, harness: &Harness, cx: &mut TestAppContext) -> f32 {
    let mut window = VisualTestContext::from_window(harness.window(cx).into(), cx);
    window.debug_bounds(part).unwrap().top().into()
}

#[gpui::test]
fn the_tab_opens_by_itself_and_fills_with_what_arms_find(cx: &mut TestAppContext) {
    let harness = open_task(&sample_debug_loop(Vec::new()), arms(), cx);
    assert!(harness.is_on_screen("no-evidence", cx));
    let found = sample_debug_loop(sample_evidence()[..2].to_vec());
    send_task(&harness, &found, cx);
    assert!(harness.is_on_screen("finding-0", cx));
    assert!(harness.is_on_screen("finding-1", cx));
    assert!(!harness.is_on_screen("no-cause", cx));
}

#[gpui::test]
fn the_tab_you_picked_stays_open(cx: &mut TestAppContext) {
    let harness = open_task(&sample_debug_loop(Vec::new()), arms(), cx);
    harness.click("diff-tab", cx);
    send_task(&harness, &sample_debug_loop(sample_evidence().to_vec()), cx);
    assert!(!harness.is_on_screen("evidence", cx));
    harness.click("evidence-tab", cx);
    assert!(harness.is_on_screen("evidence", cx));
}

#[gpui::test]
fn another_loop_has_no_evidence_tab(cx: &mut TestAppContext) {
    let mut task = sample_debug_loop(Vec::new());
    task.run.as_mut().unwrap().shows_evidence = false;
    let harness = open_task(&task, arms(), cx);
    assert!(!harness.is_on_screen("evidence-tab", cx));
    assert!(harness.is_on_screen("diff-tab", cx));
}

#[gpui::test]
fn the_evidence_is_hidden_until_you_guess(cx: &mut TestAppContext) {
    let task = guessing(sample_debug_loop(sample_evidence().to_vec()));
    let harness = open_task(&task, arms(), cx);
    assert!(harness.is_on_screen("covered-cards", cx));
    assert!(!harness.is_on_screen("finding-0", cx));
    harness.click("peek-anyway", cx);
    let sent = harness.takod.sent(method::TASK_ANSWER);
    assert_eq!(sent[0]["reply"], json!({"kind": "peek"}));
}

#[gpui::test]
fn when_no_idea_is_proven_the_tab_says_so(cx: &mut TestAppContext) {
    let mut task = sample_debug_loop(sample_evidence()[..1].to_vec());
    let gate = LoopRunState::WaitsForYou {
        text: None,
        write_to: Vec::new(),
    };
    task.run.as_mut().unwrap().state = gate.clone();
    let harness = open_task(&task, arms(), cx);
    assert!(top_of("finding-0", &harness, cx) < top_of("no-cause", &harness, cx));
    let mut proven = sample_debug_loop(sample_evidence().to_vec());
    proven.run.as_mut().unwrap().state = gate;
    send_task(&harness, &proven, cx);
    assert!(!harness.is_on_screen("no-cause", cx));
}

#[gpui::test]
fn a_click_on_the_source_opens_the_file(cx: &mut TestAppContext) {
    let task = sample_debug_loop(sample_evidence()[..1].to_vec());
    let harness = open_task(&task, arms(), cx);
    harness.click("source-0-0", cx);
    let window = harness.window(cx);
    let is_open = window.read_with(cx, |workspace, cx| {
        let view = workspace.session_view().read(cx);
        view.editor().read(cx).is_open()
    });
    assert!(is_open.unwrap());
}
