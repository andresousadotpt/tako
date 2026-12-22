use std::path::Path;

use tako_integration::arms::{Arms, params};
use tako_integration::one_agent::{OneAgent, listed_arm, listed_session};
use tako_protocol::arm::{ArmFailed, ArmId, ArmParams};
use tako_protocol::session::ArmState;
use tako_protocol::types::{SessionState, SessionStateChanged, WaitsFor};
use tako_protocol::{Notification, method};
use tako_redact::REDACTED;
use tako_testkit::sample;

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");

const HANDSHAKE: &str = "steps:\n    - expect: initialize\n    - expect: session/new\n";

const CRASH: &str = "    - expect: session/prompt\n    - crash\n";

fn failed_arm(arms: &Arms) -> (ArmId, ArmFailed) {
    let arm = arms.start("fake", "Fix the bug");
    let failed = arms.next_of(method::ARM_FAILED, &arm);
    (arm, failed)
}

fn waits_for(notification: &Notification, wanted: Option<WaitsFor>) -> bool {
    notification.method == method::SESSION_STATE
        && params::<SessionStateChanged>(notification).waits_for == wanted
}

#[test]
fn an_arm_that_crashed_is_failed_and_its_session_needs_you() {
    let agent = OneAgent::new(Path::new(FAKE_AGENT), &format!("{HANDSHAKE}{CRASH}"));
    let arms = agent.open();
    let (arm, failed) = failed_arm(&arms);
    let listed = listed_arm(&arms, &arm);
    assert_eq!(listed.state, ArmState::Failed);
    assert_eq!(listed.failure, Some(failed));
    let session = listed_session(&arms);
    assert_eq!(session.state, SessionState::NeedsYou);
    assert_eq!(session.waits_for, Some(WaitsFor::Failed));
}

#[test]
fn a_failed_arm_is_still_failed_after_takod_restarts() {
    let agent = OneAgent::new(Path::new(FAKE_AGENT), &format!("{HANDSHAKE}{CRASH}"));
    let arms = agent.open();
    let (arm, failed) = failed_arm(&arms);
    drop(arms);
    let arms = agent.open();
    let listed = listed_arm(&arms, &arm);
    assert_eq!(listed.state, ArmState::Failed);
    assert_eq!(listed.failure, Some(failed));
    assert_eq!(listed_session(&arms).waits_for, Some(WaitsFor::Failed));
}

#[test]
fn stopping_a_failed_arm_clears_its_error() {
    let agent = OneAgent::new(Path::new(FAKE_AGENT), &format!("{HANDSHAKE}{CRASH}"));
    let arms = agent.open();
    let (arm, _) = failed_arm(&arms);
    arms.next_where(|notification| waits_for(notification, Some(WaitsFor::Failed)));
    arms.app.stop_arm(&arm).unwrap();
    arms.next_where(|notification| waits_for(notification, None));
    let _: ArmParams = arms.next_of(method::ARM_STOPPED, &arm);
    let listed = listed_arm(&arms, &arm);
    assert_eq!(listed.state, ArmState::Stopped);
    assert_eq!(listed.failure, None);
    assert_eq!(listed_session(&arms).state, SessionState::Done);
}

#[test]
fn a_failed_turn_leaves_the_arm_running() {
    let script = format!(
        "{HANDSHAKE}    - expect: session/prompt\n    - error: {{ code: -32603, message: Tool crashed }}\n"
    );
    let agent = OneAgent::new(Path::new(FAKE_AGENT), &script);
    let arms = agent.open();
    let arm = arms.start("fake", "Fix the bug");
    let failed: ArmFailed = arms.next_of(method::ARM_TURN_FAILED, &arm);
    assert_eq!(failed.message, "Tool crashed");
    let listed = listed_arm(&arms, &arm);
    assert_eq!(listed.state, ArmState::Running);
    assert_eq!(listed.failure, None);
    assert_eq!(listed_session(&arms).state, SessionState::Done);
}

#[test]
fn the_error_in_the_session_file_has_its_secrets_removed() {
    let token = sample::github_token();
    let script = format!(
        "steps:\n    - expect: initialize\n    - expect:\n          method: session/new\n          error: {{ code: -32603, message: \"No access for {token}\" }}\n"
    );
    let agent = OneAgent::new(Path::new(FAKE_AGENT), &script);
    let arms = agent.open();
    failed_arm(&arms);
    let saved = agent.saved(&arms);
    assert!(
        saved.contains(&format!("No access for {REDACTED}")),
        "{saved}"
    );
    assert!(!saved.contains(&token), "{saved}");
}
