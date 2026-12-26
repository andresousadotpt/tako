use std::path::PathBuf;

use gpui::TestAppContext;
use serde_json::{Value, json};
use tako_protocol::arm::{FOLDER_ADDED, SAVED_AS_A_FOLDER};
use tako_protocol::method;
use tako_protocol::types::SessionSummary;
use tako_testkit::FakeTakod;

use super::failed_arm::{ARM, notify};
use super::{Harness, WEB_FOLDER, api_session, listed_arm, ready_agent, session};

const SCRATCH: &str = "/Users/example/.tako/scratch/api";
const SCRATCH_ID: &str = "folder/9f2c1e0";

fn session_in(folders: &[&str]) -> Value {
    let mut arm = listed_arm(ARM, "codex", false);
    arm["repo"] = json!(SCRATCH_ID);
    arm["worktree"] = json!(null);
    arm["branch"] = json!(null);
    arm["your_folder"] = json!(SCRATCH);
    let mut info = api_session(vec![arm]);
    info["folders"] = json!(folders);
    info["scratch"] = json!(SCRATCH);
    info["repos"] = json!([{"repo": SCRATCH_ID, "folder": SCRATCH}]);
    info
}

fn open(cx: &mut TestAppContext) -> Harness {
    let takod = FakeTakod::new();
    takod.set_sessions(vec![SessionSummary {
        scratch: Some(PathBuf::from(SCRATCH)),
        ..session("api", SCRATCH)
    }]);
    takod.set_reply(method::SESSION_GET, session_in(&[SCRATCH]));
    takod.set_reply(
        method::AGENT_LIST,
        json!({"agents": [ready_agent("claude-code")]}),
    );
    takod.set_reply(method::REPO_BRANCH, json!({"branch": "main"}));
    let harness = Harness::start_with(cx, takod, true);
    harness.click("session-api", cx);
    harness
}

#[gpui::test]
fn the_top_bar_and_the_sidebar_name_no_folder(cx: &mut TestAppContext) {
    let harness = open(cx);
    assert!(harness.is_on_screen("add-folder", cx));
    assert!(harness.is_on_screen("session-api", cx));
    for hidden in ["folder-api", "session-folders-api"] {
        assert!(!harness.is_on_screen(hidden, cx), "{hidden}");
    }
    assert_eq!(harness.calls_to(method::REPO_BRANCH), 0);

    notify(
        &harness,
        method::SESSION_CHANGED,
        session_in(&[SCRATCH, WEB_FOLDER]),
        cx,
    );
    assert!(harness.is_on_screen("folder-web", cx));
    assert!(harness.is_on_screen("session-folders-api", cx));
    assert!(!harness.is_on_screen("folder-api", cx));
}

#[gpui::test]
fn the_thread_says_that_your_folder_is_in_the_session(cx: &mut TestAppContext) {
    let harness = open(cx);
    assert!(!harness.is_on_screen("folder-added", cx));
    let line = json!({"sessionUpdate": FOLDER_ADDED, "folder": WEB_FOLDER});
    notify(
        &harness,
        method::ARM_UPDATE,
        json!({"arm": ARM, "update": line}),
        cx,
    );
    assert!(harness.is_on_screen("folder-added", cx));
}

#[gpui::test]
fn the_thread_says_where_the_scratch_folder_went(cx: &mut TestAppContext) {
    let harness = open(cx);
    assert!(!harness.is_on_screen("saved-as-a-folder", cx));
    let line = json!({"sessionUpdate": SAVED_AS_A_FOLDER, "folder": WEB_FOLDER});
    notify(
        &harness,
        method::ARM_UPDATE,
        json!({"arm": ARM, "update": line}),
        cx,
    );
    assert!(harness.is_on_screen("saved-as-a-folder", cx));
}
