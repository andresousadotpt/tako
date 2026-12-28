use std::time::Duration;

use super::*;
use crate::activity::StepsDone;
use crate::pull_requests::merge_order::Chip;
use crate::session_status::Tone;

const TYPING_PAUSE: Duration = Duration::from_secs(1);

pub fn chips(harness: &Harness, cx: &mut TestAppContext) -> Vec<Chip> {
    harness
        .window(cx)
        .read_with(cx, |workspace, cx| {
            let pane = workspace.session_view().read(cx).side_pane().read(cx);
            pane.story().read(cx).merge_order(cx).chips.clone()
        })
        .unwrap()
}

fn numbers(harness: &Harness, cx: &mut TestAppContext) -> Vec<Option<u64>> {
    let chips = chips(harness, cx);
    let opened = chips.into_iter().map(|chip| chip.opened);
    opened.map(|opened| Some(opened?.number)).collect()
}

fn summary(text: &str) -> Value {
    json!({"kind": "summary", "text": text})
}

#[gpui::test]
fn changes_ask_you_for_the_summary(cx: &mut TestAppContext) {
    let harness = open(no_summary(), cx);
    assert!(harness.is_on_screen("pr-summary", cx));
    assert!(harness.is_on_screen("open-prs", cx));
    let expected = StatusLine {
        tone: Tone::Working,
        text: "PR summary to write".to_string(),
    };
    assert_eq!(in_the_sidebar(cx), Some(expected));
    harness.click("pr-summary-box", cx);
    type_text(&harness, "Retry", cx);
    assert_eq!(in_the_sidebar(cx), None);
}

#[gpui::test]
fn the_summary_saves_when_you_stop_typing(cx: &mut TestAppContext) {
    let harness = open(no_summary(), cx);
    harness.click("pr-summary-box", cx);
    type_text(&harness, "Retry", cx);
    type_text(&harness, " writes", cx);
    assert!(edits(&harness).is_empty());
    cx.executor().advance_clock(TYPING_PAUSE);
    cx.run_until_parked();
    assert_eq!(edits(&harness), [summary("Retry writes")]);
}

#[gpui::test]
fn a_summary_with_hidden_characters_says_so_and_saves_the_exact_text(cx: &mut TestAppContext) {
    let harness = open(no_summary(), cx);
    assert!(!harness.is_on_screen("summary-hidden-characters", cx));
    harness.click("pr-summary-box", cx);
    type_text(&harness, "Retry\u{200b} writes", cx);
    assert!(harness.is_on_screen("summary-hidden-characters", cx));
    cx.executor().advance_clock(TYPING_PAUSE);
    cx.run_until_parked();
    assert_eq!(edits(&harness), [summary("Retry\u{200b} writes")]);
}

#[gpui::test]
fn enter_in_the_summary_starts_a_new_line(cx: &mut TestAppContext) {
    let harness = open(no_summary(), cx);
    harness.click("pr-summary-box", cx);
    type_text(&harness, "Retry", cx);
    let window = harness.window(cx);
    cx.simulate_keystrokes(window.into(), "enter");
    type_text(&harness, "Only push()", cx);
    cx.simulate_keystrokes(window.into(), "cmd-enter");
    cx.executor().advance_clock(TYPING_PAUSE);
    cx.run_until_parked();
    let sent = edits(&harness);
    let text = sent.last().unwrap()["text"].as_str().unwrap();
    assert!(text.starts_with("Retry\nOnly push()"));
    assert!(harness.takod.sent(method::ARM_PROMPT).is_empty());
}

#[gpui::test]
fn no_summary_shows_while_an_arm_works(cx: &mut TestAppContext) {
    let harness = open(sample(), cx);
    let working = json!({"arm": "writer"});
    harness
        .takod
        .notify_app(method::ARM_TURN_STARTED, Some(working));
    cx.run_until_parked();
    assert!(!harness.is_on_screen("pr-summary", cx));
    assert!(!harness.is_on_screen("open-prs", cx));
}

#[gpui::test]
fn no_summary_shows_without_changes(cx: &mut TestAppContext) {
    let mut state = sample();
    state.draft.repos.clear();
    let harness = open(state, cx);
    assert!(!harness.is_on_screen("pr-summary", cx));
    assert!(!harness.is_on_screen("open-prs", cx));
}

#[gpui::test]
fn the_summary_goes_away_once_every_pr_is_open(cx: &mut TestAppContext) {
    let harness = open(all_open(), cx);
    assert!(!harness.is_on_screen("pr-summary", cx));
    assert!(!harness.is_on_screen("open-prs", cx));
    assert_eq!(numbers(&harness, cx), [Some(212), Some(88), Some(431)]);
}

#[gpui::test]
fn the_diff_tab_shows_the_merge_order(cx: &mut TestAppContext) {
    let harness = open(second_pr_fails(), cx);
    assert_eq!(numbers(&harness, cx), [Some(212), None, None]);
}

#[gpui::test]
fn one_repo_has_no_merge_order(cx: &mut TestAppContext) {
    let mut state = sample();
    state.draft.repos.truncate(1);
    let harness = open(state, cx);
    assert!(chips(&harness, cx).is_empty());
}

#[gpui::test]
fn a_summary_from_another_app_shows_at_once(cx: &mut TestAppContext) {
    let harness = open(no_summary(), cx);
    let mut state = sample();
    state.draft.revision = 2;
    hear(&harness, &state, cx);
    let shown = harness
        .window(cx)
        .read_with(cx, |workspace, cx| {
            let view = workspace.session_view().read(cx);
            view.summary().read(cx).text(cx)
        })
        .unwrap();
    assert_eq!(shown, tako_testkit::SAMPLE_SUMMARY);
}

#[gpui::test]
fn a_lost_connection_keeps_what_you_typed(cx: &mut TestAppContext) {
    let harness = open(no_summary(), cx);
    harness.click("pr-summary-box", cx);
    type_text(&harness, "Retry writes", cx);
    harness.takod.close();
    cx.run_until_parked();
    cx.executor().advance_clock(TYPING_PAUSE);
    cx.run_until_parked();
    assert_eq!(edits(&harness).last(), Some(&summary("Retry writes")));
}

fn steps_done(cx: &mut TestAppContext) -> Option<StepsDone> {
    cx.run_until_parked();
    cx.update(|cx| {
        let connection = shell::connection(cx).read(cx);
        StepsDone::of(connection.live_sessions().session(&session())?)
    })
}

#[gpui::test]
fn the_testers_words_show_once_every_step_is_done(cx: &mut TestAppContext) {
    let harness = open(no_summary(), cx);
    the_tester_says("All 14 tests pass.", &harness.takod);
    assert_eq!(steps_done(cx), None);
    assert!(!harness.is_on_screen("steps-done", cx));
    every_step_is_done(&harness.takod);
    let done = steps_done(cx).expect("every step is done");
    assert_eq!(
        done.testers_words.as_deref(),
        Some("Tester: All 14 tests pass.")
    );
    assert!(harness.is_on_screen("steps-done", cx));
}

#[gpui::test]
fn with_no_testers_words_no_arm_ran_the_tests(cx: &mut TestAppContext) {
    let harness = open(no_summary(), cx);
    every_step_is_done(&harness.takod);
    let done = steps_done(cx).expect("every step is done");
    assert_eq!(done.testers_words, None);
    assert!(harness.is_on_screen("steps-done", cx));
}
