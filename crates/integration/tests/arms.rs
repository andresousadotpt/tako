use std::path::Path;
use std::time::Instant;

use serde_json::{Value, json};
use tako_integration::TestTakod;
use tako_integration::arms::{Arms, FakeAgent, arm_of, params, rpc_error, write_agents};
use tako_integration::git::repo_with_readme;
use tako_protocol::agent::PermissionMode;
use tako_protocol::arm::{
    AgentNotReadyData, ArmFailed, ArmId, ArmParams, ArmPaused, ArmTurnEnded, ArmUpdate, QUEUED,
};
use tako_protocol::mode::{ArmMode, ModeNotOfferedData, ModeOutcome};
use tako_protocol::permission::{PermissionAsked, PermissionClosed};
use tako_protocol::types::{SessionState, SessionStateChanged};
use tako_protocol::{Notification, code, method};
use tako_testkit::TempHome;

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");

const HANDSHAKE: &str = "steps:\n    - expect: initialize\n    - expect: session/new\n";

const MODES: &str = "modes:\n    option: mode\n    accept_edits: { value: workspace-write }\n";

const MODE_OPTION: &str = "    - expect:\n          method: session/new\n          reply:\n              configOptions:\n                  - { id: mode, name: Mode, type: select, currentValue: agent, options: [{ value: agent, name: Agent }, { value: workspace-write, name: Write }] }\n";

const CODEX_MODES: &str = "modes:\n    option: mode\n    ask: { value: read-only }\n    accept_edits: { value: workspace-write }\n    auto_review: { value: agent }\n";

const CODEX_OPTION: &str = "    - expect:\n          method: session/new\n          reply:\n              configOptions:\n                  - { id: mode, name: Mode, type: select, currentValue: agent, options: [{ value: read-only, name: Read }, { value: workspace-write, name: Write }, { value: agent, name: Agent }] }\n";

struct Running {
    arms: Arms,
    _repo: tempfile::TempDir,
}

impl std::ops::Deref for Running {
    type Target = Arms;

    fn deref(&self) -> &Arms {
        &self.arms
    }
}

fn start_with(agents: &[(&str, &str, &str)]) -> Running {
    start_with_settings(agents, "")
}

fn start_with_settings(agents: &[(&str, &str, &str)], settings: &str) -> Running {
    let home = TempHome::new();
    std::fs::write(home.path().join("settings.yaml"), settings).unwrap();
    let agents: Vec<FakeAgent> = agents
        .iter()
        .map(|(name, script, extra)| FakeAgent {
            name,
            script,
            extra,
        })
        .collect();
    write_agents(home.path(), Path::new(FAKE_AGENT), &agents);
    let takod = TestTakod::start_in(home, |config| config.shipped_agents = Vec::new());
    let repo = repo_with_readme("# api\n");
    Running {
        arms: Arms::open(takod, &[repo.path()]),
        _repo: repo,
    }
}

fn one_agent(script: &str) -> Running {
    start_with(&[("fake", script, "")])
}

fn text_of(update: &Value) -> Option<&str> {
    update.get("content")?.get("text")?.as_str()
}

fn stream_and_ask() -> String {
    format!(
        "{HANDSHAKE}    - expect: session/prompt\n    - text: Reading\n    - text: \" src/lib.rs\"\n    - send: {{ sessionUpdate: tool_call, toolCallId: edit-1, title: Edit src/lib.rs, kind: edit }}\n    - ask_permission:\n          tool_call: {{ toolCallId: edit-1, title: Edit src/lib.rs, kind: edit }}\n          expect: allow_once\n    - end_turn\n"
    )
}

#[test]
fn a_prompt_names_its_session_and_lists_with_no_session() {
    let arms = one_agent(&stream_and_ask());
    let arm = arms.start("fake", "Fix the bug");
    let asked: PermissionAsked = arms.next_of(method::PERMISSION_ASKED, &arm);
    assert_eq!(asked.session, arms.session);
    assert_eq!(
        arms.app.list_permissions(None).unwrap().permissions,
        std::slice::from_ref(&asked)
    );
    arms.app
        .answer_permission(&asked.permission, "allow-once")
        .unwrap();
    let _: PermissionClosed = params(&arms.next(method::PERMISSION_CLOSED));
    assert!(
        arms.app
            .list_permissions(None)
            .unwrap()
            .permissions
            .is_empty()
    );
}

fn next_state(arms: &Arms) -> SessionState {
    let changed: SessionStateChanged = params(&arms.next(method::SESSION_STATE));
    assert_eq!(changed.session, arms.session);
    changed.state
}

fn listed_state(arms: &Arms) -> SessionState {
    let listed = arms.app.list_sessions().unwrap().sessions;
    listed
        .iter()
        .find(|summary| summary.session == arms.session)
        .map(|summary| summary.state)
        .unwrap()
}

#[test]
fn a_session_goes_from_running_to_needs_you_to_done() {
    let arms = one_agent(&stream_and_ask());
    assert_eq!(listed_state(&arms), SessionState::Done);
    arms.start("fake", "Fix the bug");
    assert_eq!(next_state(&arms), SessionState::Running);
    let asked: PermissionAsked = params(&arms.next(method::PERMISSION_ASKED));
    assert_eq!(next_state(&arms), SessionState::NeedsYou);
    assert_eq!(listed_state(&arms), SessionState::NeedsYou);
    arms.app
        .answer_permission(&asked.permission, "allow-once")
        .unwrap();
    assert_eq!(next_state(&arms), SessionState::Running);
    assert_eq!(next_state(&arms), SessionState::Done);
    assert_eq!(listed_state(&arms), SessionState::Done);
}

#[test]
fn an_arm_streams_asks_and_stops() {
    let arms = one_agent(&stream_and_ask());
    let arm = arms.start("fake", "Fix the bug");
    arms.next(method::ARM_STARTED);
    let asked: PermissionAsked = arms.next_of(method::PERMISSION_ASKED, &arm);
    assert_eq!(asked.tool_call["toolCallId"], "edit-1");
    assert_eq!(
        arms.app
            .list_permissions(Some(&arms.session))
            .unwrap()
            .permissions,
        std::slice::from_ref(&asked)
    );
    arms.app
        .answer_permission(&asked.permission, "allow-once")
        .unwrap();
    let closed: PermissionClosed = params(&arms.next(method::PERMISSION_CLOSED));
    assert_eq!(closed.outcome, "allow-once");
    let ended: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    assert_eq!(ended.stop_reason, "end_turn");
    let history = arms.app.arm_history(&arm).unwrap().updates;
    assert_eq!(history[0]["sessionUpdate"], "user_message_chunk");
    assert_eq!(text_of(&history[1]), Some("Reading src/lib.rs"));
    assert_eq!(history[2]["sessionUpdate"], "tool_call");
    arms.app.stop_arm(&arm).unwrap();
    let stopped: ArmParams = arms.next_of(method::ARM_STOPPED, &arm);
    assert_eq!(stopped.arm, arm);
    let error = rpc_error(arms.app.arm_history(&arm));
    assert_eq!(error.code, code::NOT_FOUND);
}

#[test]
fn every_update_reaches_the_app_as_the_agent_sent_it() {
    let script = format!(
        "{HANDSHAKE}    - expect: session/prompt\n    - send: {{ sessionUpdate: current_mode_update, currentModeId: plan }}\n    - end_turn\n"
    );
    let arms = one_agent(&script);
    let arm = arms.start("fake", "Fix the bug");
    let yours: ArmUpdate = arms.next_of(method::ARM_UPDATE, &arm);
    assert_eq!(
        yours.update,
        json!({"sessionUpdate": "user_message_chunk", "content": {"type": "text", "text": "Fix the bug"}})
    );
    let update: ArmUpdate = arms.next_of(method::ARM_UPDATE, &arm);
    assert_eq!(
        update.update,
        json!({"sessionUpdate": "current_mode_update", "currentModeId": "plan"})
    );
}

#[test]
fn a_notice_stays_out_of_the_arms_text() {
    let script = format!(
        "{HANDSHAKE}    - expect: session/prompt\n    - text: Done.\n    - send: {{ sessionUpdate: notice, severity: info, title: Remote Control connected, description: Continue this session from claude.ai/code }}\n    - text: \" Tests pass.\"\n    - end_turn\n"
    );
    let arms = one_agent(&script);
    let arm = arms.start("fake", "Fix the bug");
    arms.next_of::<ArmTurnEnded>(method::ARM_TURN_ENDED, &arm);
    let history = arms.app.arm_history(&arm).unwrap().updates;
    let texts: Vec<Option<&str>> = history.iter().map(text_of).collect();
    assert_eq!(
        texts,
        [
            Some("Fix the bug"),
            Some("Done."),
            None,
            Some(" Tests pass.")
        ]
    );
    assert_eq!(history[2]["sessionUpdate"], "notice");
}

fn your_prompts(history: &[Value]) -> Vec<&str> {
    history
        .iter()
        .filter(|update| update["sessionUpdate"] == "user_message_chunk")
        .filter_map(text_of)
        .collect()
}

#[test]
fn your_prompts_reach_the_app_and_stay_in_the_history() {
    let script = format!(
        "{HANDSHAKE}    - expect: session/prompt\n    - text: One done.\n    - end_turn\n    - expect: session/prompt\n    - end_turn\n"
    );
    let arms = one_agent(&script);
    let arm = arms.start("fake", "Do one");
    let seen = arms.until(|notification| {
        notification.method == method::ARM_UPDATE && arm_of(notification) == Some(arm.0.as_str())
    });
    assert!(
        seen.iter()
            .any(|notification| notification.method == method::ARM_STARTED)
    );
    let first: ArmUpdate = params(seen.last().unwrap());
    assert_eq!(text_of(&first.update), Some("Do one"));
    let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    arms.app.prompt_arm(&arm, "Do two").unwrap();
    let second: ArmUpdate = arms.next_of(method::ARM_UPDATE, &arm);
    assert_eq!(second.update["sessionUpdate"], "user_message_chunk");
    assert_eq!(text_of(&second.update), Some("Do two"));
    let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    let history = arms.app.arm_history(&arm).unwrap().updates;
    let texts: Vec<Option<&str>> = history.iter().map(text_of).collect();
    assert_eq!(texts, [Some("Do one"), Some("One done."), Some("Do two")]);
    assert_eq!(your_prompts(&history), ["Do one", "Do two"]);
}

#[test]
fn session_get_holds_each_arms_mode_model_and_turn() {
    let script = codex_script(&format!("{ASK_IN_TURN}    - end_turn\n"));
    let arms = start_with(&[("fake", &script, CODEX_MODES)]);
    let arm = arms.start("fake", "Run the tests");
    let asked: PermissionAsked = arms.next_of(method::PERMISSION_ASKED, &arm);
    let session = arms.app.get_session(&arms.session).unwrap();
    let live = &session.arms[0];
    assert_eq!(live.arm, arm);
    assert_eq!(
        live.mode.as_ref().and_then(|mode| mode.mode),
        Some(PermissionMode::AcceptEdits)
    );
    assert_eq!(
        live.model.as_ref().map(|model| model.agent.as_str()),
        Some("fake")
    );
    assert!(live.in_turn);
    assert_eq!(live.paused, None);
    arms.app
        .answer_permission(&asked.permission, "allow-once")
        .unwrap();
    let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    let session = arms.app.get_session(&arms.session).unwrap();
    assert!(!session.arms[0].in_turn);
}

#[test]
fn a_rate_limited_turn_ends_and_session_get_holds_the_pause() {
    let limited = format!(
        "{HANDSHAKE}    - expect: session/prompt\n    - error:\n          code: -32003\n          message: Rate limit reached\n          data: {{ resetsAt: \"2999-01-01T00:00:00Z\" }}\n"
    );
    let arms = one_agent(&limited);
    let arm = arms.start("fake", "Fix the bug");
    let ended: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    assert_eq!(ended.stop_reason, QUEUED);
    let _: ArmPaused = arms.next_of(method::ARM_PAUSED, &arm);
    let session = arms.app.get_session(&arms.session).unwrap();
    let paused = session.arms[0].paused.clone().unwrap();
    assert_eq!(paused.agent, "fake");
    assert_eq!(paused.until.as_deref(), Some("2999-01-01T00:00:00Z"));
    assert!(!session.arms[0].in_turn);
}

fn is_turn_started_of(notification: &Notification, arm: &ArmId) -> bool {
    notification.method == method::ARM_TURN_STARTED && arm_of(notification) == Some(arm.0.as_str())
}

#[test]
fn a_prompt_to_a_paused_arm_starts_its_turn_after_the_resume() {
    let limited = format!(
        "{HANDSHAKE}    - expect: session/prompt\n    - error:\n          code: -32003\n          message: Rate limit reached\n          resets_in_seconds: 3\n    - expect: session/prompt\n    - end_turn\n    - expect: session/prompt\n    - end_turn\n"
    );
    let arms = one_agent(&limited);
    let arm = arms.start("fake", "Fix the bug");
    let _: ArmPaused = arms.next_of(method::ARM_PAUSED, &arm);
    arms.app.prompt_arm(&arm, "Add a test").unwrap();
    let session = arms.app.get_session(&arms.session).unwrap();
    assert!(!session.arms[0].in_turn);
    let before_the_retry = arms.until(|notification| is_turn_started_of(notification, &arm));
    assert!(
        before_the_retry
            .iter()
            .any(|notification| notification.method == method::ARM_RESUMED)
    );
    let before_your_prompt = arms.until(|notification| is_turn_started_of(notification, &arm));
    let ended: Vec<ArmTurnEnded> = before_your_prompt
        .iter()
        .filter(|notification| notification.method == method::ARM_TURN_ENDED)
        .map(params)
        .collect();
    assert_eq!(ended.len(), 1);
    assert_eq!(ended[0].stop_reason, "end_turn");
    let ended: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    assert_eq!(ended.stop_reason, "end_turn");
}

#[test]
fn a_permission_answer_twice_is_not_found() {
    let arms = one_agent(&stream_and_ask());
    let arm = arms.start("fake", "Fix the bug");
    let asked: PermissionAsked = arms.next_of(method::PERMISSION_ASKED, &arm);
    arms.app
        .answer_permission(&asked.permission, "allow-once")
        .unwrap();
    let error = rpc_error(arms.app.answer_permission(&asked.permission, "allow-once"));
    assert_eq!(error.code, code::NOT_FOUND);
}

#[test]
fn cancel_answers_open_prompts_with_cancelled() {
    let script = format!(
        "{HANDSHAKE}    - expect: session/prompt\n    - ask_permission:\n          tool_call: {{ toolCallId: run-1, title: Run npm test, kind: execute }}\n          expect: cancelled\n    - wait_for_cancel\n    - expect: session/prompt\n    - end_turn\n"
    );
    let arms = one_agent(&script);
    let arm = arms.start("fake", "Run the tests");
    let asked: PermissionAsked = arms.next_of(method::PERMISSION_ASKED, &arm);
    arms.app.cancel_arm(&arm).unwrap();
    let closed: PermissionClosed = params(&arms.next(method::PERMISSION_CLOSED));
    assert_eq!(closed.permission, asked.permission);
    assert_eq!(closed.outcome, "cancelled");
    let ended: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    assert_eq!(ended.stop_reason, "cancelled");
    arms.app.prompt_arm(&arm, "Try again").unwrap();
    let ended: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    assert_eq!(ended.stop_reason, "end_turn");
}

#[test]
fn stop_cancels_a_running_turn_and_closes_the_agent_session() {
    let script = "steps:\n    - expect:\n          method: initialize\n          reply: { agentCapabilities: { sessionCapabilities: { close: {} } } }\n    - expect: session/new\n    - expect: session/prompt\n    - wait_for_cancel\n    - expect: session/close\n";
    let arms = one_agent(script);
    let arm = arms.start("fake", "Run forever");
    arms.next(method::ARM_STARTED);
    let started = Instant::now();
    arms.app.stop_arm(&arm).unwrap();
    assert!(started.elapsed() < std::time::Duration::from_secs(6));
    let seen = arms.until(|notification| notification.method == method::ARM_STOPPED);
    assert!(
        seen.iter()
            .all(|notification| notification.method != method::ARM_FAILED)
    );
}

#[test]
fn sets_the_mode_before_the_first_prompt() {
    let script = format!(
        "steps:\n    - expect: initialize\n{MODE_OPTION}    - expect:\n          method: session/set_config_option\n          params: {{ configId: mode, value: workspace-write }}\n    - expect: session/prompt\n    - end_turn\n"
    );
    let arms = start_with(&[("fake", &script, MODES)]);
    let arm = arms.start("fake", "Fix the bug");
    let ended: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    assert_eq!(ended.stop_reason, "end_turn");
}

#[test]
fn a_mode_the_agent_doesnt_list_stops_the_arm() {
    let script = format!("steps:\n    - expect: initialize\n{MODE_OPTION}");
    let extra = "modes:\n    option: mode\n    accept_edits: { value: acceptEdits }\n";
    let arms = start_with(&[("fake", &script, extra)]);
    let arm = arms.start("fake", "Fix the bug");
    let failed: ArmFailed = arms.next_of(method::ARM_FAILED, &arm);
    assert_eq!(failed.code, code::MODE_NOT_OFFERED);
    assert_eq!(failed.message, "fake doesn't list `acceptEdits`.");
}

#[test]
fn an_agent_that_isnt_ready_is_refused() {
    let arms = one_agent(HANDSHAKE);
    let params = arms.params(None, "nobody", "Hi");
    let error = rpc_error(arms.app.start_arm(&params));
    assert_eq!(error.code, code::AGENT_NOT_READY);
    assert_eq!(
        error.data_as::<AgentNotReadyData>().unwrap().agent,
        "nobody"
    );
}

#[test]
fn another_error_fails_only_the_turn() {
    let script = format!(
        "{HANDSHAKE}    - expect: session/prompt\n    - error: {{ code: -32603, message: Tool crashed }}\n    - expect: session/prompt\n    - end_turn\n"
    );
    let arms = one_agent(&script);
    let arm = arms.start("fake", "Fix the bug");
    let failed: ArmFailed = arms.next_of(method::ARM_TURN_FAILED, &arm);
    assert_eq!(failed.message, "Tool crashed");
    arms.app.prompt_arm(&arm, "Try again").unwrap();
    let ended: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    assert_eq!(ended.stop_reason, "end_turn");
}

#[test]
fn a_crash_fails_the_arm_with_its_stderr() {
    let script = format!("{HANDSHAKE}    - expect: session/prompt\n    - crash\n");
    let arms = one_agent(&script);
    let arm = arms.start("fake", "Fix the bug");
    let failed: ArmFailed = arms.next_of(method::ARM_FAILED, &arm);
    assert_eq!(failed.message, "fake stopped.");
    assert!(
        failed
            .stderr
            .contains("fake-agent: Step 4 crashes the fake agent"),
        "{}",
        failed.stderr
    );
    let history = arms.app.arm_history(&arm).unwrap().updates;
    assert_eq!(history[0]["content"]["text"], "Fix the bug");
}

#[test]
fn a_rate_limit_pauses_only_that_agents_arms_and_goes_on() {
    let limited = format!(
        "{HANDSHAKE}    - expect: session/prompt\n    - error:\n          code: -32003\n          message: Rate limit reached\n          data: {{ resetsAt: \"2000-01-01T00:00:00Z\" }}\n    - expect: session/prompt\n    - end_turn\n"
    );
    let other = format!("{HANDSHAKE}    - expect: session/prompt\n    - wait_for_cancel\n");
    let arms = start_with(&[("fake", &limited, ""), ("other", &other, "")]);
    let calm = arms.start("other", "Read the docs");
    arms.next_where(|notification| {
        notification.method == method::ARM_STARTED && arm_of(notification) == Some(calm.0.as_str())
    });
    let arm = arms.start("fake", "Fix the bug");
    let paused: ArmPaused = arms.next_of(method::ARM_PAUSED, &arm);
    assert_eq!(paused.agent, "fake");
    assert_eq!(paused.until.as_deref(), Some("2000-01-01T00:00:00Z"));
    let seen = arms.until(|notification| {
        notification.method == method::ARM_TURN_ENDED
            && arm_of(notification) == Some(arm.0.as_str())
            && notification
                .params
                .as_ref()
                .and_then(|ended| ended.get("stop_reason"))
                == Some(&json!("end_turn"))
    });
    assert!(
        seen.iter()
            .any(|notification| notification.method == method::ARM_RESUMED)
    );
    assert!(
        seen.iter()
            .all(|notification| arm_of(notification) != Some(calm.0.as_str()))
    );
}

#[test]
fn stopping_one_arm_leaves_the_others_running() {
    let waits = format!(
        "{HANDSHAKE}    - expect: session/prompt\n    - end_turn\n    - expect: session/prompt\n    - end_turn\n"
    );
    let arms = start_with(&[("fake", &waits, ""), ("other", &waits, "")]);
    let first = arms.start("fake", "One");
    let second = arms.start("other", "Two");
    let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &first);
    arms.app.stop_arm(&first).unwrap();
    arms.app.prompt_arm(&second, "Again").unwrap();
    let ended: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &second);
    assert_eq!(ended.stop_reason, "end_turn");
    let stopped = arms.app.stop_session(&arms.session).unwrap();
    assert_eq!(stopped.arms, [second]);
}

fn set_mode_to(value: &str) -> String {
    format!(
        "    - expect:\n          method: session/set_config_option\n          params: {{ configId: mode, value: {value} }}\n"
    )
}

fn agent_sets(value: &str) -> String {
    format!(
        "    - send: {{ sessionUpdate: config_option_update, configOptions: [{{ id: mode, name: Mode, type: select, currentValue: {value}, options: [{{ value: read-only, name: Read }}, {{ value: workspace-write, name: Write }}, {{ value: agent, name: Agent }}] }}] }}\n"
    )
}

fn codex_script(after_start: &str) -> String {
    format!(
        "steps:\n    - expect: initialize\n{CODEX_OPTION}{}{after_start}",
        set_mode_to("workspace-write")
    )
}

const ONE_TURN: &str = "    - expect: session/prompt\n    - end_turn\n";

const ASK_IN_TURN: &str = "    - expect: session/prompt\n    - ask_permission:\n          tool_call: { toolCallId: run-1, title: Run npm test, kind: execute }\n          expect: allow_once\n";

#[test]
fn a_session_starts_its_arms_in_the_mode_from_settings() {
    let script = format!(
        "steps:\n    - expect: initialize\n{CODEX_OPTION}{}{ONE_TURN}",
        set_mode_to("read-only")
    );
    let arms = start_with_settings(&[("fake", &script, CODEX_MODES)], "permission_mode: ask\n");
    let arm = arms.start("fake", "Read the code");
    let mode: ArmMode = arms.next_of(method::ARM_MODE, &arm);
    assert_eq!(mode.mode, Some(PermissionMode::Ask));
    let ended: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    assert_eq!(ended.stop_reason, "end_turn");
}

#[test]
fn a_mode_the_agent_reported_before_the_change_doesnt_count() {
    let old_report = agent_sets("read-only").replace("- send:", "      updates:\n              -");
    let script = format!(
        "steps:\n    - expect: initialize\n{CODEX_OPTION}{}{old_report}    - expect: session/prompt\n{}    - end_turn\n",
        set_mode_to("workspace-write"),
        agent_sets("workspace-write"),
    );
    let arms = start_with(&[("fake", &script, CODEX_MODES)]);
    let arm = arms.start("fake", "Fix the bug");
    let seen = arms.until(|notification| {
        [
            method::ARM_TURN_ENDED,
            method::ARM_TURN_FAILED,
            method::ARM_FAILED,
        ]
        .contains(&notification.method.as_str())
            && arm_of(notification) == Some(arm.0.as_str())
    });
    let last = seen.last().unwrap();
    assert_eq!(last.method, method::ARM_TURN_ENDED, "{last:?}");
    let modes: Vec<Option<PermissionMode>> = seen
        .iter()
        .filter(|notification| notification.method == method::ARM_MODE)
        .map(|notification| params::<ArmMode>(notification).mode)
        .collect();
    assert_eq!(modes, [Some(PermissionMode::AcceptEdits)]);
}

#[test]
fn the_arm_mode_grays_out_each_mode_the_agent_doesnt_offer() {
    let arms = start_with(&[("fake", &codex_script(ONE_TURN), CODEX_MODES)]);
    let arm = arms.start("fake", "Fix the bug");
    let mode: ArmMode = arms.next_of(method::ARM_MODE, &arm);
    assert_eq!(mode.mode, Some(PermissionMode::AcceptEdits));
    let grayed: Vec<(PermissionMode, &str)> = mode
        .grayed_out
        .iter()
        .map(|grayed| (grayed.mode, grayed.reason.as_str()))
        .collect();
    assert_eq!(
        grayed,
        [
            (
                PermissionMode::ReadOnly,
                "fake doesn't offer the mode Read only."
            ),
            (
                PermissionMode::FullAccess,
                "fake doesn't offer the mode Full access."
            ),
        ]
    );
}

#[test]
fn the_header_switch_sets_the_mode_between_turns() {
    let script = codex_script(&format!("{ONE_TURN}{}{ONE_TURN}", set_mode_to("agent")));
    let arms = start_with(&[("fake", &script, CODEX_MODES)]);
    let arm = arms.start("fake", "Fix the bug");
    let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    let result = arms
        .app
        .set_session_mode(&arms.session, PermissionMode::AutoReview)
        .unwrap();
    assert_eq!(result.arms[0].arm, arm);
    assert_eq!(result.arms[0].outcome, ModeOutcome::Set);
    let mode: ArmMode = arms.next_of(method::ARM_MODE, &arm);
    assert_eq!(mode.mode, Some(PermissionMode::AutoReview));
    arms.app.prompt_arm(&arm, "Go on").unwrap();
    let ended: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    assert_eq!(ended.stop_reason, "end_turn");
}

#[test]
fn an_arm_in_a_turn_takes_the_new_mode_when_the_turn_ends() {
    let script = codex_script(&format!(
        "{ASK_IN_TURN}    - end_turn\n{}",
        set_mode_to("read-only")
    ));
    let arms = start_with(&[("fake", &script, CODEX_MODES)]);
    let arm = arms.start("fake", "Run the tests");
    let asked: PermissionAsked = arms.next_of(method::PERMISSION_ASKED, &arm);
    let result = arms
        .app
        .set_session_mode(&arms.session, PermissionMode::Ask)
        .unwrap();
    assert_eq!(result.arms[0].outcome, ModeOutcome::AfterTurn);
    arms.app
        .answer_permission(&asked.permission, "allow-once")
        .unwrap();
    let seen = arms.until(|notification| {
        notification.method == method::ARM_MODE && arm_of(notification) == Some(arm.0.as_str())
    });
    assert!(
        seen.iter()
            .any(|notification| notification.method == method::ARM_TURN_ENDED)
    );
    let mode: ArmMode = params(seen.last().unwrap());
    assert_eq!(mode.mode, Some(PermissionMode::Ask));
}

#[test]
fn a_mode_no_arm_offers_is_refused() {
    let arms = start_with(&[("fake", &codex_script(ONE_TURN), CODEX_MODES)]);
    let arm = arms.start("fake", "Fix the bug");
    let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    let error = rpc_error(
        arms.app
            .set_session_mode(&arms.session, PermissionMode::FullAccess),
    );
    assert_eq!(error.code, code::MODE_NOT_OFFERED);
    assert_eq!(
        error.data_as::<ModeNotOfferedData>().unwrap().mode,
        PermissionMode::FullAccess
    );
}

#[test]
fn follows_the_agent_to_a_stricter_mode() {
    let script = codex_script(&format!(
        "    - expect: session/prompt\n{}    - end_turn\n",
        agent_sets("read-only")
    ));
    let arms = start_with(&[("fake", &script, CODEX_MODES)]);
    let arm = arms.start("fake", "Plan it");
    let _: ArmMode = arms.next_of(method::ARM_MODE, &arm);
    let mode: ArmMode = arms.next_of(method::ARM_MODE, &arm);
    assert_eq!(mode.mode, Some(PermissionMode::Ask));
}

#[test]
fn sets_a_more_open_agent_mode_back() {
    let script = codex_script(&format!(
        "    - expect: session/prompt\n{}    - ask_permission:\n          tool_call: {{ toolCallId: run-1, title: Run npm test, kind: execute }}\n          expect: allow_once\n{}    - end_turn\n",
        agent_sets("agent"),
        set_mode_to("workspace-write")
    ));
    let arms = start_with(&[("fake", &script, CODEX_MODES)]);
    let arm = arms.start("fake", "Fix the bug");
    let asked: PermissionAsked = arms.next_of(method::PERMISSION_ASKED, &arm);
    arms.app
        .answer_permission(&asked.permission, "allow-once")
        .unwrap();
    let seen = arms.until(|notification| {
        notification.method == method::ARM_TURN_ENDED
            && arm_of(notification) == Some(arm.0.as_str())
            && notification
                .params
                .as_ref()
                .and_then(|ended| ended.get("stop_reason"))
                == Some(&json!("end_turn"))
    });
    assert!(
        seen.iter()
            .all(|notification| notification.method != method::ARM_MODE)
    );
    let ended: ArmTurnEnded = params(seen.last().unwrap());
    assert_eq!(ended.stop_reason, "end_turn");
}

#[test]
fn follows_a_more_open_agent_mode_after_your_answer() {
    let script = codex_script(&format!(
        "{ASK_IN_TURN}{}    - end_turn\n",
        agent_sets("agent")
    ));
    let arms = start_with(&[("fake", &script, CODEX_MODES)]);
    let arm = arms.start("fake", "Run the tests");
    let asked: PermissionAsked = arms.next_of(method::PERMISSION_ASKED, &arm);
    arms.app
        .answer_permission(&asked.permission, "allow-once")
        .unwrap();
    let mode: ArmMode = arms.next_of(method::ARM_MODE, &arm);
    assert_eq!(mode.mode, Some(PermissionMode::AutoReview));
    let ended: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    assert_eq!(ended.stop_reason, "end_turn");
}
