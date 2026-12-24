use std::env;

use tako_protocol::arm::{NEW_AGENT_SESSION, WORKTREE};
use tako_protocol::code;
use tako_protocol::types::NotFoundData;

use super::*;

const READER: &str = "reader";
const YOUR_PROMPT: &str = "Add retry with backoff to the sync client. Don't send a write twice.";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    Look,
    Press,
    FailTheTurn,
    NewAgentSession,
}

fn failure(message: &str, stderr: &str) -> Value {
    json!({
        "arm": READER,
        "code": -32603,
        "message": message,
        "stderr": stderr,
        "at": "2026-12-21T09:42:00Z",
    })
}

fn failed_reader() -> Value {
    let mut arm = sample_arm(READER, "claude-code", false);
    arm["state"] = json!("failed");
    arm["goes_on"] = json!(true);
    arm["failure"] = failure(
        "The agent quit.",
        "node: --experimental-vm-modules is not allowed in NODE_OPTIONS\nexit 9",
    );
    arm
}

fn takod_with(state: SessionState, reader: Value, others_work: bool) -> Arc<FakeTakod> {
    let takod = sample_takod();
    takod.set_sessions(vec![
        sample_summary(SAMPLE_SESSION, &["sync-service", "web"], state),
        sample_summary("flaky", &["web"], SessionState::Running),
        sample_summary("cache", &["api", "sync-service"], SessionState::Running),
        sample_summary("users", &["api"], SessionState::Done),
        sample_summary("eslint", &["web"], SessionState::Done),
    ]);
    let other = |name: &str, agent: &str| {
        let mut arm = sample_arm(name, agent, others_work);
        arm["state"] = json!(if others_work { "running" } else { "stopped" });
        arm
    };
    takod.set_reply(
        method::SESSION_GET,
        json!({
            "session": SAMPLE_SESSION,
            "folders": [sample_folder("sync-service"), sample_folder("web")],
            "repos": [],
            "mode": "ask",
            "model": null,
            "arms": [reader, other("writer", "codex"), other("tester", "claude-code")],
        }),
    );
    takod
}

fn failed() -> Arc<FakeTakod> {
    takod_with(SessionState::NeedsYou, failed_reader(), true)
}

fn reader_with_no_worktree() -> Value {
    let mut reader = failed_reader();
    reader["worktree"] = json!(null);
    reader["branch"] = json!(null);
    reader["failure"] = failure(
        "Can't create the worktree: fatal: could not create leading directories of '/Users/example/.tako/worktrees/github.com/acme/sync-service/add-retry/reader-1/.git': Permission denied",
        "",
    );
    reader
}

fn takod_with_no_worktree(state: SessionState, others_work: bool) -> Arc<FakeTakod> {
    let takod = takod_with(state, reader_with_no_worktree(), others_work);
    let updates = json!([{
        "sessionUpdate": "user_message_chunk",
        "content": {"type": "text", "text": YOUR_PROMPT},
    }]);
    takod.set_reply(
        method::ARM_HISTORY,
        json!({"updates": updates, "lost": false}),
    );
    takod
}

fn failed_with_no_worktree() -> Arc<FakeTakod> {
    takod_with_no_worktree(SessionState::NeedsYou, true)
}

fn no_worktree_after_a_restart() -> Arc<FakeTakod> {
    let takod = takod_with_no_worktree(SessionState::NeedsYou, false);
    takod.set_reply(method::ARM_HISTORY, json!({"updates": [], "lost": true}));
    takod
}

fn starting_with_a_new_worktree() -> Arc<FakeTakod> {
    takod_with_no_worktree(SessionState::Running, true)
}

fn starting() -> Arc<FakeTakod> {
    takod_with(SessionState::Running, failed_reader(), true)
}

fn starting_between_turns() -> Arc<FakeTakod> {
    let mut reader = failed_reader();
    reader["goes_on"] = json!(false);
    takod_with(SessionState::Running, reader, true)
}

fn agent_not_ready() -> Arc<FakeTakod> {
    let takod = failed();
    let reason = "Claude Code needs Node. Install it, then try again.";
    let refused = RpcError::new(code::AGENT_NOT_READY, reason);
    takod.fail_with(method::ARM_START_AGAIN, refused);
    takod
}

fn worktree_gone() -> Arc<FakeTakod> {
    let takod = failed();
    let worktree = env::home_dir()
        .unwrap_or_default()
        .join(".tako/worktrees/github.com/acme/sync-service/add-retry/reader-1");
    let gone = NotFoundData {
        kind: WORKTREE.to_string(),
        id: worktree.display().to_string(),
    };
    let refused = RpcError::new(code::NOT_FOUND, "The worktree is gone.").with_data(gone);
    takod.fail_with(method::ARM_START_AGAIN, refused);
    takod
}

fn after_a_restart() -> Arc<FakeTakod> {
    let takod = takod_with(SessionState::NeedsYou, failed_reader(), false);
    takod.set_reply(method::ARM_HISTORY, json!({"updates": [], "lost": true}));
    takod
}

fn running() -> Arc<FakeTakod> {
    let reader = sample_arm(READER, "claude-code", true);
    takod_with(SessionState::Running, reader, true)
}

fn send_new_agent_session(takod: &FakeTakod) {
    let updates = [
        json!({"sessionUpdate": NEW_AGENT_SESSION}),
        json!({
            "sessionUpdate": "user_message_chunk",
            "content": {"type": "text", "text": YOUR_PROMPT},
        }),
        json!({
            "sessionUpdate": "tool_call",
            "toolCallId": "call-9",
            "title": "Read lib/net.ts",
            "kind": "read",
            "status": "completed",
        }),
    ];
    for update in updates {
        let update = json!({"arm": READER, "update": update});
        takod.notify_app(method::ARM_UPDATE, Some(update));
    }
}

fn take(step: Step, takod: &FakeTakod, cx: &mut HeadlessAppContext) {
    match step {
        Step::Look => {}
        Step::Press => cx.update(|cx| {
            shell::connection(cx).update(cx, |connection, cx| {
                connection.start_arm_again(ArmId(READER.to_string()), cx)
            })
        }),
        Step::FailTheTurn => {
            let failed = failure("API Error: 500 Internal server error", "");
            takod.notify_app(method::ARM_TURN_FAILED, Some(failed));
        }
        Step::NewAgentSession => send_new_agent_session(takod),
    }
    cx.run_until_parked();
}

fn render_step(mode: ThemeMode, takod: Arc<FakeTakod>, step: Step) -> Picture {
    let mut cx = headless_app();
    takod.set_settings_file(appearance_setting(mode));
    let connector: Arc<dyn Connector> = Arc::new(FakeConnector::new(takod.clone(), true));
    cx.update(|cx| shell::set_up(connector, Rc::new(|_| {}), cx));
    cx.run_until_parked();
    let window = cx
        .open_window(size(px(SCREEN_WIDTH), px(SCREEN_HEIGHT)), |window, cx| {
            let connection = shell::connection(cx);
            cx.new(|cx| Workspace::new(connection, window, cx))
        })
        .expect("can't open the headless window");
    cx.run_until_parked();
    cx.update(|cx| {
        window.update(cx, |workspace, _, cx| {
            workspace.select(Screen::session().selection, cx);
            workspace.session_view().update(cx, |view, cx| {
                view.pick(Target::Arm(ArmId(READER.to_string())), cx)
            });
        })
    })
    .expect("can't select in the window");
    cx.run_until_parked();
    take(step, &takod, &mut cx);
    let image = cx
        .capture_screenshot(window.into())
        .expect("can't render the window");
    Picture {
        width: image.width(),
        height: image.height(),
        pixels: image.into_raw(),
    }
}

fn preview_step(name: &str, mockup: &str, takod: fn() -> Arc<FakeTakod>, step: Step) {
    let folder = output_folder();
    let light = render_step(ThemeMode::Light, takod(), step);
    let dark = render_step(ThemeMode::Dark, takod(), step);
    write_png(&light, &folder.join(format!("{name}-light.png")));
    write_png(&dark, &folder.join(format!("{name}-dark.png")));
    let mockup = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(MOCKUPS)
        .join(format!("fix-an-error/{mockup}.png"));
    write_png(
        &side_by_side(&read_png(&mockup), &half_size(&light)),
        &folder.join(format!("{name}-side-by-side.png")),
    );
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn failed_arm_screens() {
    preview_step("42-failed-arm", "42-failed-arm", failed, Step::Look);
    preview_step(
        "83-failed-arm-after-restart",
        "83-failed-arm-after-restart",
        after_a_restart,
        Step::Look,
    );
    preview_step(
        "84-failed-turn",
        "84-failed-turn",
        running,
        Step::FailTheTurn,
    );
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn starting_again_screens() {
    preview_step(
        "80-starting-again",
        "80-starting-again",
        starting,
        Step::Press,
    );
    preview_step(
        "80-between-turns",
        "80-starting-again",
        starting_between_turns,
        Step::Press,
    );
    preview_step(
        "82-new-agent-session",
        "82-new-agent-session",
        running,
        Step::NewAgentSession,
    );
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn no_worktree_screens() {
    preview_step(
        "42-no-worktree",
        "42-failed-arm",
        failed_with_no_worktree,
        Step::Look,
    );
    preview_step(
        "83-no-worktree-after-restart",
        "83-failed-arm-after-restart",
        no_worktree_after_a_restart,
        Step::Look,
    );
    preview_step(
        "80-new-worktree",
        "80-starting-again",
        starting_with_a_new_worktree,
        Step::Press,
    );
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn refused_screens() {
    let mockup = "81-start-again-refused";
    preview_step(
        "81-refused-agent-not-ready",
        mockup,
        agent_not_ready,
        Step::Press,
    );
    preview_step(
        "81-refused-worktree-gone",
        mockup,
        worktree_gone,
        Step::Press,
    );
}
