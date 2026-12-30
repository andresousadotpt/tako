use gpui::TestAppContext;
use tako_testkit::{LoopMoment, sample_loop};

use super::listed_arm;
use super::plan::{open_task, send_task};

#[gpui::test]
fn a_scribe_that_failed_leaves_one_line_in_the_thread(cx: &mut TestAppContext) {
    let mut task = sample_loop(LoopMoment::Running);
    let arms = vec![listed_arm("writer-1", "claude-code", false)];
    let harness = open_task(&task, arms, cx);
    assert!(!harness.is_on_screen("no-practice-item", cx));

    task.run.as_mut().unwrap().no_practice_item = true;
    send_task(&harness, &task, cx);

    assert!(harness.is_on_screen("no-practice-item", cx));
}
