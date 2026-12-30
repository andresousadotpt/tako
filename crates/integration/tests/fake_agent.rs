use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::sync::mpsc;
use std::thread;

use agent_client_protocol::v1::schema::{
    ContentBlock, ContentChunk, SessionUpdate, StopReason, ToolCallStatus, ToolKind,
};
use agent_client_protocol::{AcpAgent, AcpAgentConfig, Error, ErrorCode};
use serde_json::json;
use tako_integration::WAIT;
use tako_protocol::agent::AgentState;
use tako_testkit::TempHome;
use tako_testkit::fake_agent::{Answer, FakeAgentProfile, Turn, one_turn, script_path};
use takod::agents::Agents;
use takod::agents::env::AgentEnv;
use takod::agents::start::{NotReady, StartPlan};

const PROGRAM: &str = env!("CARGO_BIN_EXE_fake-agent");

async fn run_through_profile(script: &str, answer: Answer) -> Turn {
    connect_through_profile(script, answer)
        .await
        .expect("the connection to the fake agent failed")
}

async fn connect_through_profile(script: &str, answer: Answer) -> Result<Turn, Error> {
    let home = TempHome::new();
    FakeAgentProfile::write(home.path(), Path::new(PROGRAM), &script_path(script))
        .expect("can't write the fake agent profile");
    let plan = start_plan(home.path()).expect("takod didn't plan the fake agent's start");
    let agent = AcpAgent::new(AcpAgentConfig::new(plan.program).args(plan.args));
    tokio::time::timeout(WAIT, one_turn(agent, answer))
        .await
        .expect("the fake agent still ran after 10 seconds")
}

fn start_plan(home: &Path) -> Result<StartPlan, NotReady> {
    let agents = Agents::new(home, &home.join("cache"), Vec::new());
    agents.reload();
    agents.start_plan("fake", &AgentEnv::default())
}

#[test]
fn a_changed_program_doesnt_run() {
    let home = TempHome::new();
    let program = home.path().join("fake-agent");
    fs::copy(PROGRAM, &program).unwrap();
    FakeAgentProfile::write(home.path(), &program, &script_path("every-step.yaml")).unwrap();
    fs::OpenOptions::new()
        .append(true)
        .open(&program)
        .unwrap()
        .write_all(b"changed")
        .unwrap();
    let not_ready = start_plan(home.path()).unwrap_err();
    assert_eq!(not_ready.state, AgentState::Broken);
    assert!(
        not_ready.reason.contains("doesn't match its sha256"),
        "{}",
        not_ready.reason
    );
}

async fn every_step() -> Turn {
    run_through_profile("every-step.yaml", Answer::AllowOnce).await
}

fn agent_text(update: &SessionUpdate) -> &str {
    match update {
        SessionUpdate::AgentMessageChunk(ContentChunk {
            content: ContentBlock::Text(text),
            ..
        }) => &text.text,
        other => panic!("expected agent text, got {other:?}"),
    }
}

#[tokio::test]
async fn streams_text() {
    let turn = every_step().await;
    assert_eq!(agent_text(&turn.updates[0]), "Reading src/lib.rs");
}

#[tokio::test]
async fn calls_a_tool() {
    let turn = every_step().await;
    let SessionUpdate::ToolCall(call) = &turn.updates[1] else {
        panic!("expected a tool call, got {:?}", turn.updates[1]);
    };
    assert_eq!(call.tool_call_id.0.as_ref(), "edit-1");
    assert_eq!(call.kind, ToolKind::Edit);
    let SessionUpdate::ToolCallUpdate(update) = &turn.updates[2] else {
        panic!("expected a tool call update, got {:?}", turn.updates[2]);
    };
    assert_eq!(update.fields.status, Some(ToolCallStatus::Completed));
}

#[tokio::test]
async fn asks_for_permission() {
    let turn = every_step().await;
    let [request] = turn.permission_requests.as_slice() else {
        panic!(
            "expected one permission request, got {:?}",
            turn.permission_requests
        );
    };
    assert_eq!(request.tool_call.tool_call_id.0.as_ref(), "edit-1");
    let options: Vec<&str> = request
        .options
        .iter()
        .map(|option| option.option_id.0.as_ref())
        .collect();
    assert_eq!(
        options,
        ["allow-once", "allow-always", "reject-once", "reject-always"]
    );
}

#[tokio::test]
async fn sends_usage_update() {
    let turn = every_step().await;
    let SessionUpdate::UsageUpdate(usage) = &turn.updates[3] else {
        panic!("expected a usage_update, got {:?}", turn.updates[3]);
    };
    assert_eq!((usage.used, usage.size), (84210, 200_000));
}

#[tokio::test]
async fn ends_with_a_handoff() {
    let turn = every_step().await;
    assert_eq!(turn.updates.len(), 5);
    assert_eq!(
        agent_text(&turn.updates[4]),
        "## Summary\n\nThe retry goes in `src/http/client.rs`.\n\n## Decisions\n\n- Retry only on 429 and 5xx.\n\n## Files\n\n- .tako/handoffs/writer-1.md\n"
    );
    assert_eq!(turn.result.unwrap().stop_reason, StopReason::EndTurn);
}

#[tokio::test]
async fn returns_a_rate_limit_error_with_a_reset_time() {
    let turn = run_through_profile("rate-limit.yaml", Answer::AllowOnce).await;
    let error = turn.result.unwrap_err();
    assert_eq!(error.code, ErrorCode::from(-32003));
    assert_eq!(error.message, "Rate limit reached");
    assert_eq!(
        error.data,
        Some(json!({ "resetsAt": "2026-12-19T14:00:00Z" }))
    );
}

#[tokio::test]
async fn returns_a_rate_limit_error_without_a_reset_time() {
    let turn = run_through_profile("rate-limit-no-reset.yaml", Answer::AllowOnce).await;
    let error = turn.result.unwrap_err();
    assert_eq!(error.code, ErrorCode::from(-32003));
    assert_eq!(error.data, None);
}

#[tokio::test]
async fn fails_loudly_on_the_wrong_permission_answer() {
    let error = connect_through_profile("wrong-answer.yaml", Answer::AllowOnce)
        .await
        .unwrap_err();
    let stderr = error.data.unwrap().to_string();
    assert!(
        stderr.contains("fake-agent: Step 4 expects the answer reject_once"),
        "{stderr}"
    );
}

fn run_with_input(script: &Path, input: &str) -> Output {
    let mut child = Command::new(PROGRAM)
        .arg(script)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("can't start the fake agent");
    let mut stdin = child.stdin.take().expect("the fake agent has no stdin");
    stdin
        .write_all(input.as_bytes())
        .expect("can't write to the fake agent");
    drop(stdin);
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || sender.send(child.wait_with_output()));
    receiver
        .recv_timeout(WAIT)
        .expect("the fake agent still ran after 10 seconds")
        .expect("can't read the fake agent's output")
}

#[test]
fn exits_with_the_step_number_on_a_request_out_of_order() {
    let initialize = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": 1 } });
    let output = run_with_input(
        &script_path("out-of-order.yaml"),
        &format!("{initialize}\n"),
    );
    let expected = "Step 1 is expect session/new, but the fake agent got initialize";
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        format!("fake-agent: {expected}\n")
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains(expected));
}

#[test]
fn exits_with_a_clear_error_for_a_missing_script() {
    let output = run_with_input(Path::new("/no/such/script.yaml"), "");
    assert_eq!(output.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .contains("can't read the script /no/such/script.yaml")
    );
}
