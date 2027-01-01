use std::path::Path;

use gpui::TestAppContext;
use serde_json::{Value, json};
use tako_protocol::blank::{BlankCheck, BlankState};
use tako_protocol::diff::FileDiff;
use tako_protocol::explain::LineOfCode;
use tako_protocol::storage::RepoId;
use tako_protocol::task::Task;
use tako_protocol::{RpcError, method};
use tako_testkit::sample_task_with_a_blank;

use super::compare::changed;
use super::plan::{open, send_task, takod_with};
use super::pull_requests::open_with_prs;
use super::{Harness, listed_arm};

const WORKTREE: &str = "/w/.worktrees/writer-1";
const CLIENT: &str = "src/sync/client.ts";
const PATCH: &str = "@@ -40,2 +40,10 @@
 import { send } from './send'
+async function push(batch: Change[]) {
+  return withRetry(() => send(batch), giveUp)
+}
+
+
+function giveUp(error: Error, tries: number) {
+  return false
+}
 
";

fn arms() -> Vec<Value> {
    let mut writer = listed_arm("writer-1", "claude-code", false);
    writer["worktree"] = json!(WORKTREE);
    writer["repo"] = json!("github.com/example/sync-service");
    vec![writer]
}

fn shown(task: &Task, path: &str, cx: &mut TestAppContext) -> Harness {
    let takod = takod_with(task, arms());
    takod.set_reply(method::WORKTREE_WATCH, changed(path));
    let diff = FileDiff {
        patch: PATCH.to_string(),
        revision: 1,
        ..FileDiff::default()
    };
    takod.set_diff(Path::new(WORKTREE), path, diff);
    let harness = open(takod, cx);
    cx.run_until_parked();
    harness
}

fn replies(harness: &Harness) -> Vec<Value> {
    let sent = harness.takod.sent(method::TASK_BLANK);
    sent.into_iter()
        .map(|params| params["reply"].clone())
        .collect()
}

fn checked(is_right: bool) -> BlankState {
    BlankState::Done {
        check: Some(BlankCheck {
            is_right,
            why: "An auth error never goes away.".to_string(),
            at: Some(LineOfCode {
                repo: RepoId("github.com/example/sync-service".to_string()),
                path: CLIENT.to_string(),
                line: 47,
            }),
        }),
    }
}

#[gpui::test]
fn the_part_is_under_your_function(cx: &mut TestAppContext) {
    let harness = shown(&sample_task_with_a_blank(BlankState::Open), CLIENT, cx);
    assert!(harness.is_on_screen("blank-card", cx));
    assert!(harness.is_on_screen("blank-still-yours", cx));
    let under = harness.window(cx).update(cx, |workspace, _, cx| {
        let pane = workspace.session_view().read(cx).side_pane().read(cx);
        pane.story().read(cx).line_above_your_part()
    });
    assert_eq!(under.unwrap(), Some(48));
}

#[gpui::test]
fn after_many_skips_one_line_is_yours(cx: &mut TestAppContext) {
    let mut task = sample_task_with_a_blank(BlankState::Open);
    if let Some(blank) = &mut task.blank {
        (blank.line, blank.only_line) = (45, Some(46));
    }
    let harness = shown(&task, CLIENT, cx);
    assert!(harness.is_on_screen("blank-only-line", cx));
    let your_line = harness.window(cx).update(cx, |workspace, _, cx| {
        let pane = workspace.session_view().read(cx).side_pane().read(cx);
        let story = pane.story().read(cx);
        (story.your_only_line(), story.line_above_your_part())
    });
    assert_eq!(your_line.unwrap(), (Some(47), Some(48)));

    harness.click("blank-write", cx);
    harness.click("close-editor", cx);
    harness.click("blank-done", cx);
    assert_eq!(replies(&harness), [json!("done")]);

    send_task(&harness, &sample_task_with_a_blank(BlankState::Open), cx);
    assert!(!harness.is_on_screen("blank-only-line", cx));
}

#[gpui::test]
fn a_change_is_in_the_newest_worktree_of_its_repo(cx: &mut TestAppContext) {
    let repo = RepoId("github.com/example/sync-service".to_string());
    let harness = shown(&sample_task_with_a_blank(checked(false)), CLIENT, cx);
    let path = harness.window(cx).update(cx, |workspace, _, cx| {
        let view = workspace.session_view().read(cx);
        view.live(cx)?.info().path_of_a_change(&repo, CLIENT)
    });
    assert_eq!(path.unwrap(), Some(Path::new(WORKTREE).join(CLIENT)));
}

#[gpui::test]
fn write_it_opens_the_file_and_then_you_say_done(cx: &mut TestAppContext) {
    let harness = shown(&sample_task_with_a_blank(BlankState::Open), CLIENT, cx);
    assert!(!harness.is_on_screen("blank-done", cx));
    harness.click("blank-write", cx);
    assert!(replies(&harness).is_empty());
    harness.click("close-editor", cx);
    let error = RpcError::internal("You didn't change this part yet.");
    harness.takod.fail_with(method::TASK_BLANK, error);
    harness.click("blank-done", cx);
    assert!(harness.is_on_screen("blank-trouble", cx));
    harness.takod.answer_again(method::TASK_BLANK);
    harness.click("blank-done", cx);
    assert!(!harness.is_on_screen("blank-trouble", cx));
    assert_eq!(replies(&harness), [json!("done"), json!("done")]);

    send_task(&harness, &sample_task_with_a_blank(checked(true)), cx);
    assert!(!harness.is_on_screen("blank-card", cx));
    assert!(harness.is_on_screen("blank-ended", cx));
    assert!(harness.is_on_screen("blank-line", cx));
}

#[gpui::test]
fn you_can_hand_it_back(cx: &mut TestAppContext) {
    let harness = shown(&sample_task_with_a_blank(BlankState::Open), CLIENT, cx);
    harness.click("blank-hand-back", cx);
    assert_eq!(replies(&harness), [json!("hand_back")]);
    send_task(
        &harness,
        &sample_task_with_a_blank(BlankState::HandedBack),
        cx,
    );
    assert!(!harness.is_on_screen("blank-card", cx));
    assert!(!harness.is_on_screen("blank-still-yours", cx));
    assert!(harness.is_on_screen("blank-ended", cx));
}

#[gpui::test]
fn a_part_the_diff_doesnt_show_is_under_the_files_name(cx: &mut TestAppContext) {
    let mut task = sample_task_with_a_blank(BlankState::Open);
    if let Some(blank) = &mut task.blank {
        blank.name = "somewhereElse()".to_string();
    }
    let harness = shown(&task, CLIENT, cx);
    assert!(harness.is_on_screen("blank-card", cx));
}

#[gpui::test]
fn a_part_in_a_file_the_diff_doesnt_list_is_in_the_thread(cx: &mut TestAppContext) {
    let task = sample_task_with_a_blank(BlankState::Open);
    let harness = shown(&task, "src/sync/queue.ts", cx);
    assert!(harness.is_on_screen("blank-card", cx));
    assert!(!harness.is_on_screen("blank-still-yours", cx));
    harness.click("blank-write", cx);
    harness.click("close-editor", cx);
    harness.click("blank-hand-back", cx);
    assert_eq!(replies(&harness), [json!("hand_back")]);
}

#[gpui::test]
fn only_a_part_that_waits_for_you_is_shown(cx: &mut TestAppContext) {
    for state in [
        BlankState::New,
        BlankState::Refused,
        BlankState::Done { check: None },
    ] {
        let harness = shown(&sample_task_with_a_blank(state), CLIENT, cx);
        for hidden in ["blank-card", "blank-still-yours", "blank-ended"] {
            assert!(!harness.is_on_screen(hidden, cx));
        }
    }
}

#[gpui::test]
fn open_pr_waits_for_your_part(cx: &mut TestAppContext) {
    let harness = open_with_prs(cx);
    send_task(&harness, &sample_task_with_a_blank(BlankState::Open), cx);
    harness.click("open-prs", cx);
    assert!(!harness.is_on_screen("push-card", cx));
    send_task(
        &harness,
        &sample_task_with_a_blank(BlankState::HandedBack),
        cx,
    );
    harness.click("open-prs", cx);
    assert!(harness.is_on_screen("push-card", cx));
}
