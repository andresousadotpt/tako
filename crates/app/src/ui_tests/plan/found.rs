use tako_protocol::model::ModelSource;
use tako_protocol::task::{ArmOff, StakesWentUp};
use tako_testkit::{LoopMoment, sample_loop};

use super::*;

const MENUS: [&str; 3] = ["intent", "area", "stakes"];

fn typo() -> Task {
    let mut task = plan_in(PlanState::Waiting, |plan| {
        plan.arms[3].off = Some(ArmOff::NotNeeded);
        plan.arms[4].model_from = Some(ModelSource::Task);
    });
    let mut run = sample_loop(LoopMoment::Running).run.unwrap();
    run.stages.truncate(2);
    task.run = Some(run);
    task
}

#[gpui::test]
fn each_chip_changes_what_tako_found(cx: &mut TestAppContext) {
    let harness = waiting_plan(cx);
    for (chip, menu, choice) in [
        ("intent", "intent-menu", "pick-debug"),
        ("area", "area-menu", "pick-i-know-it"),
        ("stakes", "stakes-menu", "pick-high-stakes"),
    ] {
        harness.click(chip, cx);
        assert!(harness.is_on_screen(menu, cx), "{menu}");
        harness.click(choice, cx);
        assert!(!harness.is_on_screen(menu, cx), "{menu} stays open");
    }
    assert_eq!(
        changes(&harness),
        [
            json!({"kind": "intent", "intent": "debug"}),
            json!({"kind": "known", "known": true}),
            json!({"kind": "stakes", "stakes": "high"}),
        ]
    );
}

#[gpui::test]
fn after_go_the_chips_have_no_menu(cx: &mut TestAppContext) {
    let harness = open_task(&sample_task("plan-running"), Vec::new(), cx);
    for chip in MENUS {
        assert!(!harness.is_on_screen(chip, cx), "{chip}");
    }
}

#[gpui::test]
fn you_add_and_remove_arms_and_undo_a_model(cx: &mut TestAppContext) {
    let harness = open_task(&typo(), Vec::new(), cx);
    for started in ["change-arm-Read-reader", "arm-model-Read-reader"] {
        assert!(!harness.is_on_screen(started, cx), "{started}");
    }
    assert!(!harness.is_on_screen("change-arm-Write-writer", cx));
    assert!(harness.is_on_screen("arm-model-Write-writer", cx));
    assert!(!harness.is_on_screen("arm-model-Test-tester", cx));
    for line in [
        "Add starts it for this task only.",
        "It holds for the rest of this task. Your files stay as they are.",
    ] {
        assert!(harness.is_on_screen(line, cx), "{line}");
    }
    harness.click("change-arm-Test-tester", cx);
    harness.click("change-arm-Review-reviewer", cx);
    send_task(
        &harness,
        &plan_in(PlanState::Waiting, |plan| plan.arms[3].off = None),
        cx,
    );
    harness.click("change-arm-Test-tester", cx);
    let tester = |kind: &str| json!({"kind": kind, "stage": "Test", "arm_file": "tester"});
    assert_eq!(
        changes(&harness),
        [
            tester("add_arm"),
            json!({"kind": "arm_model", "stage": "Review", "arm_file": "reviewer", "model": null}),
            tester("leave_out_arm"),
        ]
    );
}

#[gpui::test]
fn an_arms_model_menu_changes_it_for_this_task(cx: &mut TestAppContext) {
    let harness = waiting_plan(cx);
    harness.click("arm-model-Write-writer", cx);
    assert!(harness.is_on_screen("model-picker", cx));
    harness.click("model-agent-claude-code", cx);
    let model = json!({"agent": "claude-code", "name": null, "effort": null});
    let sent = &changes(&harness)[0];
    assert_eq!(sent["kind"], "arm_model");
    assert_eq!(sent["arm_file"], "writer");
    assert_eq!(sent["model"]["agent"], model["agent"]);
}

#[gpui::test]
fn a_change_that_fails_says_why(cx: &mut TestAppContext) {
    let harness = waiting_plan(cx);
    harness.takod.close_on(method::TASK_CHANGE_PLAN);
    harness.click("change-arm-Test-tester", cx);
    assert!(harness.is_on_screen("composer-error", cx));
}

#[gpui::test]
fn a_card_says_that_the_stakes_went_up(cx: &mut TestAppContext) {
    let mut task = sample_loop(LoopMoment::Running);
    let harness = open_task(&task, Vec::new(), cx);
    assert!(!harness.is_on_screen("stakes-went-up", cx));
    task.plan.as_mut().unwrap().stakes_went_up = Some(StakesWentUp {
        name: "Writer".to_string(),
        path: "src/auth/login.ts".to_string(),
    });
    send_task(&harness, &task, cx);
    assert!(harness.is_on_screen("stakes-went-up", cx));
}
