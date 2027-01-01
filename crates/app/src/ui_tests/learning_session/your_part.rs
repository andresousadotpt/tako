use tako_protocol::blank::BlankState;
use tako_protocol::method;
use tako_testkit::{sample_check, sample_versions};

use super::*;
use crate::ui_tests::plan::send_task;

fn part(state: BlankState) -> LessonMoment {
    LessonMoment::YourPart {
        state,
        versions: None,
    }
}

fn part_with_both(state: BlankState) -> LessonMoment {
    LessonMoment::YourPart {
        state,
        versions: Some(sample_versions()),
    }
}

fn blank_replies(harness: &Harness) -> Vec<Value> {
    replies(harness, method::TASK_BLANK)
}

#[gpui::test]
fn your_part_is_in_the_thread(cx: &mut TestAppContext) {
    let harness = lesson(part(BlankState::Open), cx);
    assert!(harness.is_on_screen("step-Do it-Now", cx));
    assert!(harness.is_on_screen("blank-card", cx));
    assert!(!harness.is_on_screen("blank-still-yours", cx));
    harness.click("blank-write", cx);
    harness.click("close-editor", cx);
    harness.click("blank-done", cx);
    assert_eq!(blank_replies(&harness), [json!("done")]);

    let checks = BlankState::Done { check: None };
    send_task(&harness, &sample_lesson(part(checks)), cx);
    assert!(harness.is_on_screen("the-coach-checks", cx));
    assert!(!harness.is_on_screen("blank-go-on", cx));
}

#[gpui::test]
fn the_coach_says_what_it_thinks_and_you_go_on(cx: &mut TestAppContext) {
    let checked = sample_check(true, "It stops after the third try.");
    let harness = lesson(part(checked), cx);
    assert!(harness.is_on_screen("what-the-coach-says", cx));
    assert!(!harness.is_on_screen("your-version", cx));
    harness.click("blank-go-on", cx);
    assert_eq!(blank_replies(&harness), [json!("go_on")]);
}

#[gpui::test]
fn you_can_change_it_after_the_coach_finds_a_gap(cx: &mut TestAppContext) {
    let checked = sample_check(false, "An auth error never goes away.");
    let harness = lesson(part(checked), cx);
    harness.click("blank-change", cx);
    assert_eq!(blank_replies(&harness), [json!("change_it")]);
    harness.click("close-editor", cx);
    send_task(&harness, &sample_lesson(part(BlankState::Open)), cx);
    assert!(harness.is_on_screen("blank-done", cx));
}

#[gpui::test]
fn after_a_try_you_see_both_versions(cx: &mut TestAppContext) {
    let checked = sample_check(false, "Yours waits the same time after each try.");
    let harness = lesson(part_with_both(checked), cx);
    assert!(harness.is_on_screen("your-version", cx));
    assert!(harness.is_on_screen("the-writers-version", cx));
    assert!(harness.is_on_screen("blank-change", cx));
}

#[gpui::test]
fn a_part_that_wasnt_checked_can_be_checked_again(cx: &mut TestAppContext) {
    let harness = lesson(part(BlankState::NotChecked), cx);
    assert!(harness.is_on_screen("your-part-not-checked", cx));
    harness.click("blank-check-again", cx);
    send_task(&harness, &sample_lesson(part(BlankState::NotChecked)), cx);
    harness.click("blank-go-on", cx);
    assert_eq!(
        blank_replies(&harness),
        [json!("check_again"), json!("go_on")]
    );
}

#[gpui::test]
fn a_part_you_hand_back_shows_the_writers(cx: &mut TestAppContext) {
    let harness = lesson(part(BlankState::Open), cx);
    harness.click("blank-hand-back", cx);
    assert_eq!(blank_replies(&harness), [json!("hand_back")]);

    let mut versions = sample_versions();
    versions.yours = None;
    let moment = LessonMoment::YourPart {
        state: BlankState::HandedBack,
        versions: Some(versions),
    };
    send_task(&harness, &sample_lesson(moment), cx);
    assert!(harness.is_on_screen("the-writers-version", cx));
    assert!(!harness.is_on_screen("your-version", cx));
    harness.click("blank-go-on", cx);
    assert_eq!(blank_replies(&harness)[1], json!("go_on"));
}
