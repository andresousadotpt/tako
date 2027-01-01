use std::time::Duration;

use tako_protocol::method;

use super::*;
use crate::ui_tests::plan::send_task;

fn used(seconds: u32) -> tako_protocol::task::Task {
    let mut task = sample_lesson(LessonMoment::HasNoPart);
    if let Some(own) = &mut task.learning {
        own.time.seconds = seconds;
    }
    task
}

fn passes(seconds: u64, cx: &mut TestAppContext) {
    for _ in 0..seconds {
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
    }
}

#[gpui::test]
fn the_time_goes_to_takod_once_a_minute(cx: &mut TestAppContext) {
    let harness = lesson(LessonMoment::HasNoPart, cx);
    assert!(harness.is_on_screen("learning-time", cx));
    passes(61, cx);
    let used = json!({"kind": "used", "seconds": 60});
    assert_eq!(replies(&harness, method::TASK_TIME), [used]);
}

#[gpui::test]
fn an_answer_takes_the_time_with_it(cx: &mut TestAppContext) {
    let harness = lesson(LessonMoment::HasNoPart, cx);
    passes(5, cx);
    harness.click("learning-go-on", cx);
    let used = json!({"kind": "used", "seconds": 5});
    assert_eq!(replies(&harness, method::TASK_TIME), [used]);
}

#[gpui::test]
fn no_time_passes_after_the_end(cx: &mut TestAppContext) {
    let harness = lesson(LessonMoment::Done, cx);
    assert!(!harness.is_on_screen("learning-time", cx));
    passes(61, cx);
    assert!(replies(&harness, method::TASK_TIME).is_empty());
}

#[gpui::test]
fn when_the_time_is_up_you_can_keep_going(cx: &mut TestAppContext) {
    let harness = lesson(LessonMoment::HasNoPart, cx);
    assert!(!harness.is_on_screen("time-is-up", cx));
    send_task(&harness, &used(25 * 60), cx);
    assert!(harness.is_on_screen("time-is-up", cx));
    harness.click("keep-going", cx);
    let sent = replies(&harness, method::TASK_TIME);
    assert_eq!(sent, [json!({"kind": "keep_going"})]);

    let mut task = used(25 * 60);
    if let Some(own) = &mut task.learning {
        own.time.has_no_limit = true;
    }
    send_task(&harness, &task, cx);
    assert!(!harness.is_on_screen("time-is-up", cx));
}
