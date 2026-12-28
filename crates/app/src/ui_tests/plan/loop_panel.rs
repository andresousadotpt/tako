use tako_protocol::storage::RepoId;
use tako_protocol::task::ArmOff;

use super::*;
use crate::ui_tests::side_pane::narrow::resize;

const USUAL_TABS: [&str; 3] = ["diff-tab", "terminal-tab-button", "files-tab"];

fn terminal() -> Value {
    json!({
        "terminal": "1",
        "session": "retry",
        "folder": FOLDER,
        "arm": null,
        "title": "zsh",
        "program": null,
        "exit": null,
    })
}

fn set_terminals(harness: &Harness, terminals: &[Value], cx: &mut TestAppContext) {
    let changed = json!({"session": "retry", "terminals": terminals});
    harness
        .takod
        .notify_app(method::TERMINAL_CHANGED, Some(changed));
    cx.run_until_parked();
}

fn shown_tabs(harness: &Harness, cx: &mut TestAppContext) -> Vec<&'static str> {
    let mut tabs = vec!["thread-tab", "loop-tab"];
    tabs.extend(USUAL_TABS);
    tabs.retain(|tab| harness.is_on_screen(tab, cx));
    tabs
}

#[gpui::test]
fn the_loop_panel_is_there_while_the_plan_waits(cx: &mut TestAppContext) {
    let harness = waiting_plan(cx);
    assert!(harness.is_on_screen("loop-panel", cx));
    assert!(shown_tabs(&harness, cx).is_empty());
    let used = top_of(&harness, "used-level", cx);
    assert!(top_of(&harness, "which-loop", cx) < used);
    assert!(used < top_of(&harness, "loop-arms", cx));
    send_task(&harness, &sample_task("plan-running"), cx);
    assert!(!harness.is_on_screen("loop-panel", cx));
    assert_eq!(shown_tabs(&harness, cx), USUAL_TABS);
}

#[gpui::test]
fn the_usual_tabs_show_while_an_arm_writes_the_plan(cx: &mut TestAppContext) {
    let task = plan_in(PlanState::Writing, |_| {});
    let harness = open_task(&task, vec![splitter(true)], cx);
    assert!(!harness.is_on_screen("loop-panel", cx));
    assert_eq!(shown_tabs(&harness, cx), USUAL_TABS);
}

#[gpui::test]
fn undo_turns_an_arm_on_again_for_the_session(cx: &mut TestAppContext) {
    let harness = waiting_plan(cx);
    harness.click("undo-off-Skeptic", cx);
    let place = json!({"in": "session", "session": "retry"});
    assert_eq!(
        harness.takod.sent(method::ARM_FILE_SET_OFF),
        [json!({"name": "skeptic", "is_off": false, "place": place})]
    );
    assert!(!harness.is_on_screen("cant-turn-on", cx));
    harness.takod.close_on(method::ARM_FILE_SET_OFF);
    harness.click("undo-off-Skeptic", cx);
    assert!(harness.is_on_screen("cant-turn-on", cx));
}

fn skeptic_is(off: ArmOff) -> Task {
    plan_in(PlanState::Waiting, |plan| plan.arms[5].off = Some(off))
}

fn repos_of_the_session() -> Vec<RepoId> {
    let repo = |name: &str| RepoId(format!("github.com/example/{name}"));
    vec![repo("sync-service"), repo("web")]
}

fn turned_on(harness: &Harness) -> Vec<Value> {
    let sent = harness.takod.sent(method::ARM_FILE_SET_OFF);
    let place = |params: Value| {
        assert_eq!(params["name"], "skeptic");
        assert_eq!(params["is_off"], false);
        params["place"].clone()
    };
    sent.into_iter().map(place).collect()
}

#[gpui::test]
fn turn_on_asks_where_and_turns_the_arm_on_there(cx: &mut TestAppContext) {
    let harness = waiting_plan(cx);
    send_task(&harness, &skeptic_is(ArmOff::You), cx);
    harness.click("turn-on-skeptic", cx);
    harness.click("turn-on-Everywhere", cx);
    assert!(!harness.is_on_screen("turn-on-menu", cx));
    assert_eq!(turned_on(&harness), [json!({"in": "you"})]);
}

#[gpui::test]
fn turn_on_works_for_one_repo_or_for_all_of_them(cx: &mut TestAppContext) {
    let harness = waiting_plan(cx);
    let off = ArmOff::Repos(repos_of_the_session());
    send_task(&harness, &skeptic_is(off), cx);
    let place = |folder: &str| json!({"in": "repo", "folder": folder});
    harness.click("turn-on-skeptic", cx);
    harness.click("turn-on-In web", cx);
    assert_eq!(turned_on(&harness), [place("/w/web")]);
    harness.click("turn-on-skeptic", cx);
    harness.click("turn-on-In both repos", cx);
    let both = turned_on(&harness).split_off(1);
    assert_eq!(both.len(), 2);
    assert!(both.contains(&place("/w/sync-service")) && both.contains(&place("/w/web")));
}

#[gpui::test]
fn the_error_goes_when_the_arm_is_on_again(cx: &mut TestAppContext) {
    let harness = waiting_plan(cx);
    send_task(&harness, &skeptic_is(ArmOff::You), cx);
    harness.takod.close_on(method::ARM_FILE_SET_OFF);
    harness.click("turn-on-skeptic", cx);
    harness.click("turn-on-Everywhere", cx);
    assert!(harness.is_on_screen("cant-turn-on", cx));
    let on = plan_in(PlanState::Waiting, |plan| plan.arms[5].off = None);
    send_task(&harness, &on, cx);
    assert!(!harness.is_on_screen("cant-turn-on", cx));
}

#[gpui::test]
fn an_arm_that_a_repo_turned_off_has_no_undo(cx: &mut TestAppContext) {
    let harness = waiting_plan(cx);
    assert!(harness.is_on_screen("undo-off-Skeptic", cx));
    let task = plan_in(PlanState::Waiting, |plan| {
        let skeptic = &mut plan.arms[5];
        skeptic.off = Some(ArmOff::Repos(skeptic.repos.clone()));
    });
    send_task(&harness, &task, cx);
    assert!(!harness.is_on_screen("undo-off-Skeptic", cx));
    let everywhere = plan_in(PlanState::Waiting, |plan| {
        plan.arms[5].off = Some(ArmOff::You);
    });
    send_task(&harness, &everywhere, cx);
    assert!(!harness.is_on_screen("undo-off-Skeptic", cx));
}

#[gpui::test]
fn a_narrow_window_has_a_thread_and_a_loop_tab(cx: &mut TestAppContext) {
    let harness = waiting_plan(cx);
    resize(&harness, 900., cx);
    assert!(harness.is_on_screen("plan-card", cx));
    assert_eq!(shown_tabs(&harness, cx), ["thread-tab", "loop-tab"]);
    harness.click("loop-tab", cx);
    assert!(harness.is_on_screen("loop-panel", cx));
    assert!(!harness.is_on_screen("plan-card", cx));
    send_task(&harness, &sample_task("plan-running"), cx);
    assert!(harness.is_on_screen("plan-card", cx));
    assert!(!harness.is_on_screen("loop-tab", cx));
}

#[gpui::test]
fn the_tabs_show_while_the_session_has_a_terminal(cx: &mut TestAppContext) {
    let harness = waiting_plan(cx);
    set_terminals(&harness, &[terminal()], cx);
    let with_the_loop = ["loop-tab", "diff-tab", "terminal-tab-button", "files-tab"];
    assert_eq!(shown_tabs(&harness, cx), with_the_loop);
    assert!(harness.is_on_screen("loop-panel", cx));
    harness.click("diff-tab", cx);
    assert!(!harness.is_on_screen("loop-panel", cx));
    set_terminals(&harness, &[], cx);
    assert!(shown_tabs(&harness, cx).is_empty());
    assert!(harness.is_on_screen("loop-panel", cx));
}

#[gpui::test]
fn a_narrow_window_with_a_terminal_has_five_tabs(cx: &mut TestAppContext) {
    let harness = waiting_plan(cx);
    set_terminals(&harness, &[terminal()], cx);
    resize(&harness, 900., cx);
    assert_eq!(shown_tabs(&harness, cx).len(), 5);
    assert!(harness.is_on_screen("plan-card", cx));
}

#[gpui::test]
fn a_plan_that_arrives_opens_the_loop_tab(cx: &mut TestAppContext) {
    let harness = open_task(&sample_task("plan-running"), Vec::new(), cx);
    set_terminals(&harness, &[terminal()], cx);
    harness.click("files-tab", cx);
    send_task(&harness, &sample_task("plan-waiting"), cx);
    assert!(harness.is_on_screen("loop-panel", cx));
    assert!(harness.is_on_screen("diff-tab", cx));
}

#[gpui::test]
fn after_go_only_the_loop_tab_leaves(cx: &mut TestAppContext) {
    let harness = waiting_plan(cx);
    set_terminals(&harness, &[terminal()], cx);
    harness.click("files-tab", cx);
    send_task(&harness, &sample_task("plan-running"), cx);
    assert_eq!(shown_tabs(&harness, cx), USUAL_TABS);
    assert!(harness.is_on_screen("no-changed-files", cx));
}

#[gpui::test]
fn a_terminal_you_open_shows_in_its_tab(cx: &mut TestAppContext) {
    let harness = waiting_plan(cx);
    harness.takod.close_on(method::TERMINAL_OPEN);
    update_view(&harness, cx, |view, cx| {
        let pane = view.side_pane().clone();
        pane.update(cx, |pane, cx| pane.open_terminal(FOLDER.into(), cx));
    });
    assert!(harness.is_on_screen("terminal-tab", cx));
    assert!(harness.is_on_screen("loop-tab", cx));
}
