use std::env;

use tako_protocol::arm::WRITES_IN_YOUR_FOLDER;
use tako_protocol::session::WhyOnlyReads;

use super::*;

const FOLDER_ID: &str = "folder/9f2c1e0";
const MOCKUP: &str = "ship-a-feature/210-arm-in-your-folder.png";

fn arm_in(folder: &Path, name: &str, mode: &str) -> Value {
    let mut arm = sample_arm(name, "claude-code", true);
    arm["repo"] = json!(FOLDER_ID);
    arm["worktree"] = json!(null);
    arm["branch"] = json!(null);
    arm["your_folder"] = json!(folder);
    arm["mode"]["mode"] = json!(mode);
    arm
}

fn takod_in(folder: &Path, mode: &str, only_reads: Value, arms: &[Value]) -> Arc<FakeTakod> {
    let takod = sample_takod();
    takod.set_reply(
        method::SESSION_GET,
        json!({
            "session": SAMPLE_SESSION,
            "folders": [folder],
            "repos": [{"repo": FOLDER_ID, "folder": folder}],
            "mode": mode,
            "only_reads": only_reads,
            "model": null,
            "arms": arms,
        }),
    );
    takod.set_reply(method::REPO_BRANCH, json!({"branch": null}));
    takod.set_reply(
        method::REPO_LIST,
        json!({"repos": [{"repo": FOLDER_ID, "folders": [folder]}], "last_used": {}}),
    );
    takod.set_sessions(vec![SessionSummary {
        folders: vec![folder.to_path_buf()],
        ..sample_summary(SAMPLE_SESSION, &[], SessionState::Running)
    }]);
    takod
}

fn your_prompt() -> Value {
    json!({
        "sessionUpdate": "user_message_chunk",
        "content": {"type": "text", "text": "Add an exercise about lifetimes."},
    })
}

fn one_arm_writes() -> Arc<FakeTakod> {
    let course = sample_folder("course");
    let mut waiting = arm_in(&course, "writer-2", "ask");
    waiting["waits_for"] = json!("writer-1");
    let arms = [
        arm_in(&course, "writer-1", "ask"),
        waiting,
        arm_in(&course, "reader-1", "read_only"),
    ];
    let takod = takod_in(&course, "ask", json!(null), &arms);
    let line = json!({
        "sessionUpdate": WRITES_IN_YOUR_FOLDER,
        "arm": "writer-1",
        "folder": course,
    });
    takod.set_reply(
        method::ARM_HISTORY,
        json!({"updates": [your_prompt(), line], "lost": false}),
    );
    takod
}

fn arms_only_read() -> Arc<FakeTakod> {
    let documents = env::home_dir().unwrap_or_default().join("Documents");
    let only_reads = json!({"folder": documents, "why": WhyOnlyReads::BigFolder});
    let arms = [arm_in(&documents, "reader-1", "read_only")];
    let takod = takod_in(&documents, "read_only", only_reads, &arms);
    takod.set_reply(
        method::ARM_HISTORY,
        json!({"updates": [your_prompt()], "lost": false}),
    );
    takod
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn plain_folder_screens() {
    let one_arm_writes = Screen {
        takod: one_arm_writes,
        ..Screen::session()
    };
    preview_screen("210-one-arm-writes", MOCKUP, one_arm_writes);
    let arms_only_read = Screen {
        takod: arms_only_read,
        ..Screen::session()
    };
    preview_screen("210-arms-only-read", MOCKUP, arms_only_read);
}
