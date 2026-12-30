use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use serde_json::json;
use tako_protocol::types::SessionId;

use super::*;
use crate::copies::Copies;
use crate::git::{LOCAL_LIMIT, test_repo};
use crate::practice::calls::samples::requests;
use crate::worktrees::test_worktree::TestWorktree;

const ERROR: &str = "expected 200, got Promise";
const BEFORE: &str = "send()\n";
const AFTER: &str = "await send()\n";
const ABORTED: &str = "2 passed\n[Command was aborted before completion]";
const FIX: &str = "client.ts\n-send()\n+await send()";

struct Arm {
    test: TestWorktree,
    trees: FolderTrees,
    watch: FixWatch,
    runs: u32,
}

impl Arm {
    fn new() -> Arm {
        let test = TestWorktree::new();
        test.ignore("*.log\n");
        test.write("client.ts", BEFORE);
        let trees = FolderTrees::of_a_worktree(&test_repo::git(), test.path()).unwrap();
        let mut watch = FixWatch::default();
        watch.turn_began(Some(&trees), true);
        Arm {
            test,
            trees,
            watch,
            runs: 0,
        }
    }

    fn hear(&mut self, update: &Value, turn_was_stopped: bool) -> Option<FixedError> {
        let requests = requests();
        let is_shown = |file: &Path| !file.ends_with(".env");
        let watched = Watched {
            trees: &self.trees,
            is_shown: &is_shown,
            requests: Some(&requests),
        };
        self.watch.hear(&watched, update, turn_was_stopped)
    }

    fn starts_in(&mut self, folder: Option<&str>) -> String {
        self.runs += 1;
        let id = format!("run-{}", self.runs);
        let input = json!({ "command": "npm test", "cwd": folder });
        let call = json!({"sessionUpdate": "tool_call", "toolCallId": id, "rawInput": input});
        assert_eq!(self.hear(&call, false), None);
        id
    }

    fn asks_for(&mut self, id: &str, about: Value) {
        let mut call = json!({"sessionUpdate": "tool_call", "toolCallId": id, "status": "pending"});
        let about = about.as_object().unwrap().clone();
        call.as_object_mut().unwrap().extend(about);
        assert_eq!(self.hear(&call, false), None);
    }

    fn starts(&mut self) -> String {
        self.starts_in(None)
    }

    fn ends(&mut self, id: &str, status: &str, output: &str) -> Option<FixedError> {
        self.hear(&ended(id, status, output), false)
    }

    fn fails(&mut self) {
        let id = self.starts();
        assert_eq!(self.ends(&id, "failed", ERROR), None);
    }

    fn passes(&mut self) -> Option<FixedError> {
        let id = self.starts();
        self.ends(&id, "completed", "2 passed")
    }

    fn fixes(&self) {
        self.test.write("client.ts", AFTER);
    }

    fn fix_found(&mut self) -> Option<String> {
        self.passes().map(|fixed| fixed.fix)
    }
}

fn ended(id: &str, status: &str, output: &str) -> Value {
    let content = json!([{ "type": "content", "content": { "type": "text", "text": output } }]);
    json!({"sessionUpdate": "tool_call_update", "toolCallId": id, "status": status, "content": content})
}

fn said(id: &str, status: &str) -> Value {
    json!({"sessionUpdate": "tool_call_update", "toolCallId": id, "status": status})
}

#[test]
fn a_fix_that_no_edit_tool_made_counts() {
    let mut arm = Arm::new();
    arm.fails();
    arm.fixes();
    let fixed = arm.passes().unwrap();
    assert_eq!(fixed.error, ERROR);
    assert_eq!(fixed.fix, FIX);
    assert_eq!(fixed.passed_with, "npm test");
}

#[test]
fn a_rerun_announced_before_the_fix_ran_still_sees_it() {
    let mut arm = Arm::new();
    arm.fails();
    arm.asks_for("sed-1", json!({"kind": "execute"}));
    let rerun = arm.starts();
    arm.fixes();
    assert_eq!(arm.ends("sed-1", "completed", ""), None);
    let fixed = arm.ends(&rerun, "completed", "2 passed").unwrap();
    assert_eq!(fixed.fix, FIX);
}

#[test]
fn a_new_file_is_a_change_too() {
    let mut arm = Arm::new();
    arm.fails();
    arm.test.write("src/key.ts", "const key = 1\n");
    assert_eq!(arm.fix_found().as_deref(), Some("key.ts\n+const key = 1"));
}

#[test]
fn a_rerun_with_no_change_proves_nothing() {
    let mut arm = Arm::new();
    arm.fails();
    assert_eq!(arm.fix_found(), None);
}

#[test]
fn what_the_test_run_writes_itself_is_no_fix() {
    let mut arm = Arm::new();
    let first = arm.starts();
    arm.test.write("report.xml", "<failed/>\n");
    assert_eq!(arm.ends(&first, "failed", ERROR), None);
    let second = arm.starts();
    arm.asks_for("read-1", json!({"kind": "read"}));
    arm.test.write("report.xml", "<passed/>\n");
    assert_eq!(arm.ends("read-1", "completed", ""), None);
    assert_eq!(arm.ends(&second, "completed", "2 passed"), None);
}

#[test]
fn a_call_that_ends_in_the_middle_of_the_test_run_makes_no_fix() {
    let other_subagent = json!({"claudeCode": {"parentToolUseId": "agent-1"}});
    for (when, before_the_run, status, other) in [
        ("reads", true, "pending", json!({"kind": "read"})),
        ("searches", true, "pending", json!({"kind": "search"})),
        ("runs", true, "in_progress", json!({"kind": "execute"})),
        ("came later", false, "pending", json!({"kind": "execute"})),
        (
            "is of a subagent",
            true,
            "pending",
            json!({"kind": "execute", "_meta": other_subagent}),
        ),
    ] {
        let mut arm = Arm::new();
        arm.test.write("report.xml", "<failed/>\n");
        arm.fails();
        if before_the_run {
            arm.asks_for("other-1", other.clone());
        }
        let rerun = arm.starts();
        arm.hear(&said(&rerun, status), false);
        if !before_the_run {
            arm.asks_for("other-1", other);
        }
        arm.test.write("report.xml", "<passed/>\n");
        assert_eq!(arm.ends("other-1", "completed", ""), None);
        let passed = arm.ends(&rerun, "completed", "2 passed");
        assert_eq!(passed, None, "the other call {when}");
    }
}

#[test]
fn a_call_that_ends_in_the_middle_of_the_test_run_leaves_a_clear_fix() {
    for (status, kind) in [("pending", "read"), ("in_progress", "execute")] {
        let mut arm = Arm::new();
        arm.fails();
        arm.asks_for("other-1", json!({ "kind": kind }));
        arm.fixes();
        let rerun = arm.starts();
        arm.hear(&said(&rerun, status), false);
        assert_eq!(arm.ends("other-1", "completed", ""), None);
        let fixed = arm.ends(&rerun, "completed", "2 passed").unwrap();
        assert_eq!(fixed.fix, FIX, "{status} {kind}");
    }
}

#[test]
fn news_from_a_test_run_that_started_before_the_failure_reads_nothing() {
    let mut arm = Arm::new();
    let first = arm.starts();
    let second = arm.starts();
    assert_eq!(arm.ends(&first, "failed", ERROR), None);
    arm.test.write("report.xml", "<passed/>\n");
    arm.hear(&said(&second, "in_progress"), false);
    assert_eq!(arm.ends(&second, "completed", "2 passed"), None);
}

#[test]
fn a_read_that_takes_too_long_leaves_no_fix() {
    let mut arm = Arm::new();
    arm.trees.until(Instant::now());
    arm.fails();
    arm.trees.until(Instant::now() + LOCAL_LIMIT);
    arm.fixes();
    assert_eq!(arm.fix_found(), None);
}

#[test]
fn a_change_in_an_ignored_file_or_outside_the_folder_proves_nothing() {
    let mut arm = Arm::new();
    arm.fails();
    arm.test.write("debug.log", "retry\n");
    fs::write(arm.test.home.path().join("client.ts"), AFTER).unwrap();
    assert_eq!(arm.fix_found(), None);
}

#[test]
fn a_hidden_file_never_shows_in_the_fix() {
    let mut arm = Arm::new();
    arm.fails();
    arm.test.write(".env", "KEY=1\n");
    assert_eq!(arm.fix_found(), None);
}

#[test]
fn only_the_first_hundred_changed_files_are_read() {
    let mut arm = Arm::new();
    for made in [99, 100] {
        arm.fails();
        for number in 0..made {
            let empty = format!("build-{made}/{number:03}.txt");
            arm.test.write(&empty, "");
        }
        arm.test.write("client.ts", &format!("send({made})\n"));
        assert_eq!(arm.fix_found().is_some(), made < 100, "{made}");
    }
}

#[test]
fn a_rerun_in_another_folder_is_another_command() {
    let mut arm = Arm::new();
    arm.fails();
    arm.fixes();
    let other = arm.starts_in(Some("/work/api"));
    assert_eq!(arm.ends(&other, "completed", "2 passed"), None);
}

#[test]
fn a_run_with_no_failure_before_it_proves_nothing() {
    let mut arm = Arm::new();
    arm.fixes();
    assert_eq!(arm.fix_found(), None);
}

#[test]
fn a_command_that_was_interrupted_is_no_pass() {
    let mut arm = Arm::new();
    arm.fails();
    arm.fixes();
    let aborted = arm.starts();
    assert_eq!(arm.ends(&aborted, "completed", ABORTED), None);
    let stopped = arm.starts();
    let update = ended(&stopped, "completed", "2 passed");
    assert_eq!(arm.hear(&update, true), None);
    assert_eq!(arm.fix_found().as_deref(), Some(FIX));
}

#[test]
fn a_command_that_you_refused_leaves_the_failure() {
    let mut arm = Arm::new();
    arm.fails();
    arm.fixes();
    let refused = arm.starts();
    let mut update = ended(&refused, "failed", "You said no.");
    update["_meta"] = json!({"claudeCode": {"nonExecutionKind": "user-rejected"}});
    assert_eq!(arm.hear(&update, false), None);
    assert_eq!(arm.passes().unwrap().error, ERROR);
}

#[test]
fn a_fix_in_a_later_turn_counts_when_nobody_changed_the_folder_in_between() {
    let mut arm = Arm::new();
    arm.fails();
    arm.watch.turn_ended(Some(&arm.trees));
    arm.watch.turn_began(Some(&arm.trees), true);
    arm.fixes();
    assert_eq!(arm.fix_found().as_deref(), Some(FIX));
}

#[test]
fn a_change_between_two_turns_is_not_this_arms_fix() {
    let mut arm = Arm::new();
    arm.fails();
    arm.watch.turn_ended(Some(&arm.trees));
    arm.fixes();
    arm.watch.turn_began(Some(&arm.trees), true);
    assert_eq!(arm.fix_found(), None);
}

#[test]
fn a_turn_that_doesnt_hold_the_folder_proves_nothing() {
    let mut arm = Arm::new();
    arm.watch.turn_began(Some(&arm.trees), false);
    arm.fails();
    arm.fixes();
    assert_eq!(arm.fix_found(), None);
}

#[test]
fn a_folder_with_no_repo_shows_the_fix_too() {
    let home = tempfile::tempdir().unwrap();
    let folder = tempfile::tempdir().unwrap();
    fs::write(folder.path().join("client.ts"), BEFORE).unwrap();
    let session = SessionId("course".to_string());
    let git = test_repo::git();
    let copies = Copies::new(&git, home.path(), &session, folder.path(), "0a1b2c");
    let mut trees = FolderTrees::of_a_plain_folder(Arc::new(copies), folder.path()).unwrap();
    let failed = trees.now().unwrap();
    fs::write(folder.path().join("client.ts"), AFTER).unwrap();
    let edits = trees.edits(&failed, &trees.now().unwrap(), &|_| true);
    let fixed = FixedError::of(ERROR, &edits.unwrap(), "npm test".to_string());
    assert_eq!(fixed.unwrap().fix, FIX);
    assert!(trees.until(Instant::now()).now().is_err());
}
