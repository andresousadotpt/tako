use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use serde_json::Value;
use tako_integration::arms::Arms;
use tako_integration::one_agent::{OneAgent, listed_arm, text_of};
use tako_protocol::arm::{ArmFailed, ArmId, ArmParams, ArmPaused, ArmTurnEnded};
use tako_protocol::method;
use tako_protocol::session::ArmState;

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");

const LOADS: &str = "steps:\n    - expect:\n          method: initialize\n          reply: { agentCapabilities: { loadSession: true } }\n";

const LIMITED: &str = "    - expect: session/new\n    - expect: session/prompt\n    - error:\n          code: -32003\n          message: Rate limit reached\n          data: { resetsAt: \"2999-01-01T00:00:00Z\" }\n";

const LOAD_FAILS: &str = "    - expect:\n          method: session/load\n          error: { code: -32603, message: No network }\n";

const NEW: &str = "    - expect: session/new\n";

const TURN: &str = "    - expect: session/prompt\n    - text: Done\n    - end_turn\n";

const CRASH: &str = "    - expect: session/prompt\n    - crash\n";

const CRASH_AFTER_AN_UPDATE: &str =
    "    - expect: session/prompt\n    - text: Reading\n    - crash\n";

fn with_two_waiting_prompts() -> (OneAgent, ArmId) {
    let agent = OneAgent::new(Path::new(FAKE_AGENT), &format!("{LOADS}{LIMITED}"));
    let arms = agent.open();
    let arm = arms.start("fake", "Fix the bug");
    let _: ArmPaused = arms.next_of(method::ARM_PAUSED, &arm);
    arms.app.prompt_arm(&arm, "Add a test").unwrap();
    assert_keeps_both(&agent, &arms);
    (agent, arm)
}

fn assert_keeps_both(agent: &OneAgent, arms: &Arms) {
    let saved = agent.saved(arms);
    assert!(saved.contains("- resend: Fix the bug"), "{saved}");
    assert!(saved.contains("- Add a test"), "{saved}");
}

#[test]
fn a_start_that_fails_keeps_the_waiting_prompts() {
    let (agent, arm) = with_two_waiting_prompts();
    agent.write_script(&format!("{LOADS}{LOAD_FAILS}"));
    let arms = agent.open();
    let failed: ArmFailed = arms.next_of(method::ARM_FAILED, &arm);
    assert_eq!(failed.message, "No network");
    assert_eq!(listed_arm(&arms, &arm).state, ArmState::Failed);
    assert_keeps_both(&agent, &arms);
}

fn crashed(script: &str) -> (OneAgent, Arms, ArmId) {
    let agent = OneAgent::new(Path::new(FAKE_AGENT), script);
    let arms = agent.open();
    let arm = arms.start("fake", "Fix the bug");
    let _: ArmFailed = arms.next_of(method::ARM_FAILED, &arm);
    (agent, arms, arm)
}

fn executable(folder: &Path, name: &str, body: &str) -> PathBuf {
    let path = folder.join(name);
    fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    path
}

fn fake_agent_that_first(folder: &Path, command: &str) -> PathBuf {
    executable(
        folder,
        "wrapped-agent",
        &format!("{command}\nexec '{FAKE_AGENT}' \"$@\""),
    )
}

fn written_pid(program: &Path) -> libc::pid_t {
    let file = program.with_file_name("wrapped-agent.pid");
    fs::read_to_string(file).unwrap().trim().parse().unwrap()
}

fn texts(updates: &[Value]) -> Vec<String> {
    updates
        .iter()
        .map(|update| text_of(&update["content"]))
        .collect()
}

#[test]
fn a_crash_before_any_update_keeps_the_prompt_and_no_agent_session() {
    let (agent, arms, _) = crashed(&format!("{LOADS}{NEW}{CRASH}"));
    let saved = agent.saved(&arms);
    assert!(saved.contains("- resend: Fix the bug"), "{saved}");
    assert!(saved.contains("agent_session: null"), "{saved}");
}

#[test]
fn a_crash_after_an_update_keeps_the_prompt_and_the_agent_session() {
    let (agent, arms, _) = crashed(&format!("{LOADS}{NEW}{CRASH_AFTER_AN_UPDATE}"));
    let saved = agent.saved(&arms);
    assert!(saved.contains("- tako: Go on"), "{saved}");
    assert!(saved.contains("prompt: Fix the bug"), "{saved}");
    assert!(saved.contains("agent_session: fake-session"), "{saved}");
}

#[test]
fn a_crash_between_turns_leaves_nothing_to_send() {
    let folder = tempfile::tempdir().unwrap();
    let program = fake_agent_that_first(folder.path(), "echo $$ > \"$0.pid\"");
    let agent = OneAgent::new(&program, &format!("{LOADS}{NEW}{TURN}"));
    let arms = agent.open();
    let arm = arms.start("fake", "Fix the bug");
    let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    assert_eq!(
        unsafe { libc::kill(written_pid(&program), libc::SIGKILL) },
        0
    );
    let _: ArmFailed = arms.next_of(method::ARM_FAILED, &arm);
    let saved = agent.saved(&arms);
    assert!(saved.contains("queue: []"), "{saved}");
    assert!(saved.contains("agent_session: fake-session"), "{saved}");
}

#[test]
fn a_failed_arm_keeps_its_transcript_and_looking_at_it_starts_nothing() {
    let (agent, arms, arm) = crashed(&format!("{LOADS}{NEW}{CRASH_AFTER_AN_UPDATE}"));
    let requests = agent.methods().len();
    let history = arms.app.arm_history(&arm).unwrap().updates;
    assert_eq!(texts(&history), ["Fix the bug", "Reading"]);
    drop(arms);
    let arms = agent.open();
    let history = arms.app.arm_history(&arm).unwrap().updates;
    assert!(history.is_empty(), "{history:?}");
    assert_eq!(listed_arm(&arms, &arm).state, ArmState::Failed);
    assert_eq!(agent.methods().len(), requests);
}

#[test]
fn a_prompt_brings_a_failed_arm_back_and_goes_last() {
    let (agent, arms, arm) = crashed(&format!("{LOADS}{NEW}{CRASH_AFTER_AN_UPDATE}"));
    agent.write_script(&format!("{LOADS}    - expect: session/load\n{TURN}{TURN}"));
    arms.app.prompt_arm(&arm, "Add a test").unwrap();
    let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    assert_eq!(agent.prompts_sent(), ["Fix the bug", "Go on", "Add a test"]);
    let listed = listed_arm(&arms, &arm);
    assert_eq!(listed.state, ArmState::Running);
    assert_eq!(listed.failure, None);
}

#[test]
fn a_prompt_behind_a_turn_survives_a_restart() {
    let waits = "    - expect: session/prompt\n    - text: Reading\n    - wait_for_cancel\n";
    let agent = OneAgent::new(Path::new(FAKE_AGENT), &format!("{LOADS}{NEW}{waits}"));
    let arms = agent.open();
    let arm = arms.start("fake", "Fix the bug");
    let _: ArmParams = arms.next_of(method::ARM_TURN_STARTED, &arm);
    arms.app.prompt_arm(&arm, "Add a test").unwrap();
    drop(arms);
    agent.write_script(&format!("{LOADS}    - expect: session/load\n{TURN}"));
    let arms = agent.open();
    let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    assert_eq!(agent.prompts_sent(), ["Fix the bug", "Add a test"]);
}

#[test]
fn a_program_that_outlives_the_agent_is_gone_when_the_arm_fails() {
    let folder = tempfile::tempdir().unwrap();
    let program = fake_agent_that_first(
        folder.path(),
        "sleep 60 </dev/null >/dev/null 2>&1 & echo $! > \"$0.pid\"",
    );
    let agent = OneAgent::new(&program, &format!("{LOADS}{NEW}{CRASH}"));
    let arms = agent.open();
    let arm = arms.start("fake", "Fix the bug");
    let _: ArmFailed = arms.next_of(method::ARM_FAILED, &arm);
    assert_eq!(unsafe { libc::kill(written_pid(&program), 0) }, -1);
}
