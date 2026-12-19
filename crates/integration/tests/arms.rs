use std::fs;
use std::path::Path;
use std::time::Instant;

use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tako_integration::{TestTakod, WAIT};
use tako_protocol::arm::{
    AgentNotReadyData, ArmFailed, ArmId, ArmParams, ArmPaused, ArmStartParams, ArmTurnEnded,
    ArmUpdate,
};
use tako_protocol::permission::{PermissionAsked, PermissionClosed};
use tako_protocol::types::{ClientKind, SessionId};
use tako_protocol::{CallError, Client, Notification, code, method};
use tako_testkit::TempHome;
use tako_testkit::fake_agent::FakeAgentProfile;

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");

const HANDSHAKE: &str = "steps:\n    - expect: initialize\n    - expect: session/new\n";

const MODES: &str = "modes:\n    option: mode\n    accept_edits: { value: workspace-write }\n";

const MODE_OPTION: &str = "    - expect:\n          method: session/new\n          reply:\n              configOptions:\n                  - { id: mode, name: Mode, type: select, currentValue: agent, options: [{ value: agent, name: Agent }, { value: workspace-write, name: Write }] }\n";

struct Arms {
    _takod: TestTakod,
    app: Client,
    session: SessionId,
    _folder: tempfile::TempDir,
}

fn agent_profile(home: &Path, name: &str, script: &str, extra: &str) -> String {
    let script_path = home.join(format!("{name}-script.yaml"));
    fs::write(&script_path, script).unwrap();
    let profile = FakeAgentProfile::write(home, Path::new(FAKE_AGENT), &script_path).unwrap();
    let yaml = fs::read_to_string(&profile.path).unwrap();
    fs::remove_file(&profile.path).unwrap();
    yaml.replace("name: fake", &format!("name: {name}")) + extra
}

fn start_with(agents: &[(&str, &str, &str)]) -> Arms {
    let home = TempHome::new();
    let profiles: Vec<(String, String)> = agents
        .iter()
        .map(|(name, script, extra)| {
            (
                name.to_string(),
                agent_profile(home.path(), name, script, extra),
            )
        })
        .collect();
    for (name, yaml) in profiles {
        fs::write(
            home.path().join("agents").join(format!("{name}.yaml")),
            yaml,
        )
        .unwrap();
    }
    let takod = TestTakod::start_in(home, |config| config.shipped_agents = Vec::new());
    let folder = tempfile::tempdir().unwrap();
    let test = takod.connect_as(ClientKind::Test);
    let session = test
        .open_session(vec![folder.path().to_path_buf()])
        .unwrap()
        .session;
    let app = takod.connect_as(ClientKind::App);
    Arms {
        _takod: takod,
        app,
        session,
        _folder: folder,
    }
}

fn one_agent(script: &str) -> Arms {
    start_with(&[("fake", script, "")])
}

impl Arms {
    fn start(&self, agent: &str, prompt: &str) -> ArmId {
        let params = ArmStartParams {
            session: self.session.clone(),
            agent: agent.to_string(),
            prompt: prompt.to_string(),
        };
        self.app.start_arm(&params).expect("arm.start failed").arm
    }

    fn next(&self, method: &str) -> Notification {
        self.next_where(|notification| notification.method == method)
    }

    fn next_of<T: DeserializeOwned>(&self, method: &str, arm: &ArmId) -> T {
        let notification = self.next_where(|notification| {
            notification.method == method && arm_of(notification) == Some(arm.0.as_str())
        });
        params(&notification)
    }

    fn next_where(&self, wanted: impl Fn(&Notification) -> bool) -> Notification {
        self.until(wanted).pop().unwrap()
    }

    fn until(&self, wanted: impl Fn(&Notification) -> bool) -> Vec<Notification> {
        let started = Instant::now();
        let mut seen = Vec::new();
        loop {
            let left = WAIT.saturating_sub(started.elapsed());
            let notification = self
                .app
                .notifications()
                .recv_timeout(left)
                .unwrap_or_else(|error| panic!("no notification in time: {error}. Saw {seen:?}"));
            let found = wanted(&notification);
            seen.push(notification);
            if found {
                return seen;
            }
        }
    }
}

fn arm_of(notification: &Notification) -> Option<&str> {
    notification.params.as_ref()?.get("arm")?.as_str()
}

fn params<T: DeserializeOwned>(notification: &Notification) -> T {
    serde_json::from_value(notification.params.clone().unwrap()).unwrap()
}

fn text_of(update: &Value) -> Option<&str> {
    update.get("content")?.get("text")?.as_str()
}

fn rpc_error(result: Result<impl std::fmt::Debug, CallError>) -> tako_protocol::RpcError {
    match result {
        Err(CallError::Rpc(error)) => error,
        other => panic!("expected an error from takod, got {other:?}"),
    }
}

fn stream_and_ask() -> String {
    format!(
        "{HANDSHAKE}    - expect: session/prompt\n    - text: Reading\n    - text: \" src/lib.rs\"\n    - send: {{ sessionUpdate: tool_call, toolCallId: edit-1, title: Edit src/lib.rs, kind: edit }}\n    - ask_permission:\n          tool_call: {{ toolCallId: edit-1, title: Edit src/lib.rs, kind: edit }}\n          expect: allow_once\n    - end_turn\n"
    )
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
            .list_permissions(&arms.session)
            .unwrap()
            .permissions,
        std::slice::from_ref(&asked)
    );
    arms.app
        .answer_permission(&asked.permission, "allow_once")
        .unwrap();
    let closed: PermissionClosed = params(&arms.next(method::PERMISSION_CLOSED));
    assert_eq!(closed.outcome, "allow_once");
    let ended: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    assert_eq!(ended.stop_reason, "end_turn");
    let history = arms.app.arm_history(&arm).unwrap().updates;
    assert_eq!(text_of(&history[0]), Some("Reading src/lib.rs"));
    assert_eq!(history[1]["sessionUpdate"], "tool_call");
    arms.app.stop_arm(&arm).unwrap();
    let stopped: ArmParams = arms.next_of(method::ARM_STOPPED, &arm);
    assert_eq!(stopped.arm, arm);
    let error = rpc_error(arms.app.arm_history(&arm));
    assert_eq!(error.code, code::NOT_FOUND);
}

#[test]
fn every_update_reaches_the_app_as_the_agent_sent_it() {
    let script = format!(
        "{HANDSHAKE}    - expect: session/prompt\n    - send: {{ sessionUpdate: usage_update, used: 84210, size: 200000 }}\n    - end_turn\n"
    );
    let arms = one_agent(&script);
    let arm = arms.start("fake", "Fix the bug");
    let update: ArmUpdate = arms.next_of(method::ARM_UPDATE, &arm);
    assert_eq!(
        update.update,
        json!({"sessionUpdate": "usage_update", "used": 84210, "size": 200000})
    );
}

#[test]
fn a_permission_answer_twice_is_not_found() {
    let arms = one_agent(&stream_and_ask());
    let arm = arms.start("fake", "Fix the bug");
    let asked: PermissionAsked = arms.next_of(method::PERMISSION_ASKED, &arm);
    arms.app
        .answer_permission(&asked.permission, "allow_once")
        .unwrap();
    let error = rpc_error(arms.app.answer_permission(&asked.permission, "allow_once"));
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
    let params = ArmStartParams {
        session: arms.session.clone(),
        agent: "nobody".to_string(),
        prompt: "Hi".to_string(),
    };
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
    let failed: ArmFailed = arms.next_of(method::ARM_FAILED, &arm);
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
    assert_eq!(rpc_error(arms.app.arm_history(&arm)).code, code::NOT_FOUND);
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
