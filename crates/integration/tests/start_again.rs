use std::fs;
use std::path::Path;
use std::thread;
use std::time::Duration;

use tako_integration::arms::{Arms, rpc_error};
use tako_integration::one_agent::{
    CRASH, CRASH_AFTER_AN_UPDATE, LOADS, NEW, OneAgent, TURN, listed_arm, listed_session, texts,
    wrapped_agent, written_pid,
};
use tako_protocol::arm::{
    AgentNotReadyData, ArmFailed, ArmId, ArmParams, ArmStarted, ArmTurnEnded, NEW_AGENT_SESSION,
};
use tako_protocol::attach::ArmBusyData;
use tako_protocol::session::ArmState;
use tako_protocol::types::{ClientKind, NotFoundData, SessionState};
use tako_protocol::{code, method};

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");

const LOAD: &str = "    - expect: session/load\n";

fn crashed(crash: &str) -> (OneAgent, Arms, ArmId) {
    OneAgent::crashed(Path::new(FAKE_AGENT), &format!("{LOADS}{NEW}{crash}"))
}

fn load_answers(code: i32, message: &str) -> String {
    format!(
        "    - expect:\n          method: session/load\n          error: {{ code: {code}, message: {message} }}\n"
    )
}

fn start_again_and_end_the_turn(arms: &Arms, arm: &ArmId) {
    arms.app.start_arm_again(arm).unwrap();
    let _: ArmStarted = arms.next_of(method::ARM_STARTED, arm);
    let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, arm);
}

fn transcript(arms: &Arms, arm: &ArmId) -> Vec<String> {
    texts(&arms.app.arm_history(arm).unwrap().updates)
}

fn last_method(agent: &OneAgent) -> String {
    agent.methods().last().unwrap().clone()
}

#[test]
fn a_crash_after_an_update_loads_the_agent_session_and_goes_on() {
    let (agent, arms, arm) = crashed(CRASH_AFTER_AN_UPDATE);
    agent.write_script(&format!("{LOADS}{LOAD}{TURN}"));
    start_again_and_end_the_turn(&arms, &arm);
    assert_eq!(agent.prompts_sent(), ["Fix the bug", "Go on"]);
    let listed = listed_arm(&arms, &arm);
    assert_eq!(listed.state, ArmState::Running);
    assert_eq!(listed.failure, None);
    assert!(agent.saved(&arms).contains("queue: []"));
}

#[test]
fn a_crash_before_an_update_sends_the_prompt_to_a_new_agent_session() {
    let (agent, arms, arm) = crashed(CRASH);
    agent.write_script(&format!("{LOADS}{NEW}{TURN}"));
    start_again_and_end_the_turn(&arms, &arm);
    assert_eq!(agent.prompts_sent(), ["Fix the bug", "Fix the bug"]);
    assert_eq!(transcript(&arms, &arm), ["Fix the bug", "Done"]);
}

#[test]
fn a_lost_agent_session_becomes_a_new_one_that_gets_your_prompt() {
    let (agent, arms, arm) = crashed(CRASH_AFTER_AN_UPDATE);
    let lost = load_answers(-32002, "Not found");
    agent.write_script(&format!("{LOADS}{lost}{NEW}{TURN}"));
    start_again_and_end_the_turn(&arms, &arm);
    assert_eq!(agent.prompts_sent(), ["Fix the bug", "Fix the bug"]);
    assert_eq!(
        transcript(&arms, &arm),
        [
            "Fix the bug",
            "Reading",
            NEW_AGENT_SESSION,
            "Fix the bug",
            "Done"
        ]
    );
}

#[test]
fn an_agent_that_cant_load_gets_a_new_agent_session() {
    let (agent, arms, arm) = OneAgent::crashed(
        Path::new(FAKE_AGENT),
        &format!("steps:\n    - expect: initialize\n{NEW}{CRASH_AFTER_AN_UPDATE}"),
    );
    agent.write_script(&format!("steps:\n    - expect: initialize\n{NEW}{TURN}"));
    start_again_and_end_the_turn(&arms, &arm);
    assert_eq!(agent.prompts_sent(), ["Fix the bug", "Fix the bug"]);
}

#[test]
fn another_error_on_load_fails_again_and_keeps_the_agent_session() {
    let (agent, arms, arm) = crashed(CRASH_AFTER_AN_UPDATE);
    let fails = load_answers(-32603, "No network");
    agent.write_script(&format!("{LOADS}{fails}"));
    arms.app.start_arm_again(&arm).unwrap();
    let failed: ArmFailed = arms.next_of(method::ARM_FAILED, &arm);
    assert_eq!(failed.message, "No network");
    assert_eq!(last_method(&agent), "session/load");
    let saved = agent.saved(&arms);
    assert!(saved.contains("agent_session: fake-session"), "{saved}");
    assert!(saved.contains("- tako: Go on"), "{saved}");
    agent.write_script(&format!("{LOADS}{LOAD}{TURN}"));
    start_again_and_end_the_turn(&arms, &arm);
    assert_eq!(agent.prompts_sent(), ["Fix the bug", "Go on"]);
}

#[test]
fn a_second_crash_keeps_the_turn_once() {
    let (agent, arms, arm) = crashed(CRASH_AFTER_AN_UPDATE);
    agent.write_script(&format!("{LOADS}{LOAD}{CRASH}"));
    arms.app.start_arm_again(&arm).unwrap();
    let _: ArmFailed = arms.next_of(method::ARM_FAILED, &arm);
    let saved = agent.saved(&arms);
    assert_eq!(saved.matches("- tako: Go on").count(), 1, "{saved}");
    assert_eq!(
        saved.matches("    prompt: Fix the bug").count(),
        1,
        "{saved}"
    );
}

#[test]
fn many_presses_at_once_start_the_arm_once() {
    let (agent, arms, arm) = crashed(CRASH_AFTER_AN_UPDATE);
    agent.write_script(&format!("{LOADS}{LOAD}{TURN}"));
    let windows: Vec<_> = (0..4)
        .map(|_| arms.takod.connect_as(ClientKind::App))
        .collect();
    thread::scope(|scope| {
        for window in &windows {
            scope.spawn(|| window.start_arm_again(&arm).unwrap());
        }
    });
    let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    arms.app.start_arm_again(&arm).unwrap();
    thread::sleep(Duration::from_millis(300));
    assert_eq!(agent.prompts_sent(), ["Fix the bug", "Go on"]);
    let loads = agent.methods();
    let loads = loads.iter().filter(|name| *name == "session/load");
    assert_eq!(loads.count(), 1);
}

#[test]
fn the_session_runs_while_its_arm_starts_again() {
    let (agent, arms, arm) = crashed(CRASH_AFTER_AN_UPDATE);
    assert_eq!(listed_session(&arms).state, SessionState::NeedsYou);
    agent.write_script(&format!(
        "{LOADS}{LOAD}    - expect: session/prompt\n    - wait_for_cancel\n"
    ));
    arms.app.start_arm_again(&arm).unwrap();
    assert_eq!(listed_session(&arms).state, SessionState::Running);
    let _: ArmParams = arms.next_of(method::ARM_TURN_STARTED, &arm);
    assert_eq!(listed_session(&arms).state, SessionState::Running);
    arms.app.cancel_arm(&arm).unwrap();
    let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    assert_eq!(listed_session(&arms).state, SessionState::Done);
}

#[test]
fn a_takod_restart_keeps_the_way_back() {
    let (agent, arms, arm) = crashed(CRASH_AFTER_AN_UPDATE);
    drop(arms);
    agent.write_script(&format!("{LOADS}{LOAD}{TURN}"));
    let arms = agent.open();
    assert_eq!(listed_arm(&arms, &arm).state, ArmState::Failed);
    assert_eq!(agent.prompts_sent(), ["Fix the bug"]);
    start_again_and_end_the_turn(&arms, &arm);
    assert_eq!(agent.prompts_sent(), ["Fix the bug", "Go on"]);
}

#[test]
fn a_missing_worktree_refuses_the_start() {
    let (agent, arms, arm) = crashed(CRASH_AFTER_AN_UPDATE);
    let worktree = listed_arm(&arms, &arm).worktree.unwrap();
    fs::remove_dir_all(&worktree).unwrap();
    let refused = rpc_error(arms.app.start_arm_again(&arm));
    assert_eq!(refused.code, code::NOT_FOUND);
    assert_eq!(refused.message, "The worktree is gone.");
    let data: NotFoundData = refused.data_as().unwrap();
    assert_eq!(data.kind, "worktree");
    assert_eq!(data.id, worktree.display().to_string());
    assert_still_failed(&agent, &arms, &arm);
}

#[test]
fn an_agent_that_isnt_ready_refuses_the_start() {
    let folder = tempfile::tempdir().unwrap();
    let program = wrapped_agent(folder.path(), FAKE_AGENT, "");
    let script = format!("{LOADS}{NEW}{CRASH_AFTER_AN_UPDATE}");
    let (agent, arms, arm) = OneAgent::crashed(&program, &script);
    fs::remove_file(&program).unwrap();
    let refused = rpc_error(arms.app.start_arm_again(&arm));
    assert_eq!(refused.code, code::AGENT_NOT_READY);
    let data: AgentNotReadyData = refused.data_as().unwrap();
    assert_eq!(data.agent, "fake");
    assert_still_failed(&agent, &arms, &arm);
}

#[test]
fn a_takod_that_waits_to_restart_refuses_the_start() {
    let waits = "    - expect: session/prompt\n    - text: Reading\n    - wait_for_cancel\n";
    let (agent, arms, arm) = crashed(CRASH_AFTER_AN_UPDATE);
    agent.write_script(&format!("{LOADS}{NEW}{waits}"));
    let other = arms.start("fake", "Add a test");
    let _: ArmParams = arms.next_of(method::ARM_TURN_STARTED, &other);
    arms.app.quit_when_idle().unwrap();
    let refused = rpc_error(arms.app.start_arm_again(&arm));
    assert_eq!(refused.code, code::DRAINING);
    assert_still_failed(&agent, &arms, &arm);
}

#[test]
fn a_failed_arm_can_be_attached_when_no_prompt_waits() {
    let folder = tempfile::tempdir().unwrap();
    let program = wrapped_agent(folder.path(), FAKE_AGENT, "echo $$ > \"$0.pid\"");
    let agent = OneAgent::with_profile(
        &program,
        &format!("{LOADS}{NEW}{TURN}"),
        "attach: /bin/echo {session}\n",
    );
    let arms = agent.open();
    let arm = arms.start("fake", "Fix the bug");
    let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    assert_eq!(
        unsafe { libc::kill(written_pid(&program), libc::SIGKILL) },
        0
    );
    let _: ArmFailed = arms.next_of(method::ARM_FAILED, &arm);
    assert!(!listed_arm(&arms, &arm).goes_on);
    let cli = arms.takod.connect_as(ClientKind::Cli);
    cli.attach_arm(&arm).unwrap();
    let listed = listed_arm(&arms, &arm);
    assert_eq!(listed.state, ArmState::Attached);
    assert_eq!(listed.failure, None);
    let refused = rpc_error(arms.app.start_arm_again(&arm));
    assert_eq!(refused.code, code::ARM_BUSY);
    let data: ArmBusyData = refused.data_as().unwrap();
    assert!(data.attached);
}

#[test]
fn a_failed_arm_with_a_waiting_prompt_cant_be_attached() {
    let agent = OneAgent::with_profile(
        Path::new(FAKE_AGENT),
        &format!("{LOADS}{NEW}{CRASH_AFTER_AN_UPDATE}"),
        "attach: /bin/echo {session}\n",
    );
    let arms = agent.open();
    let arm = arms.start("fake", "Fix the bug");
    let _: ArmFailed = arms.next_of(method::ARM_FAILED, &arm);
    let cli = arms.takod.connect_as(ClientKind::Cli);
    let refused = rpc_error(cli.attach_arm(&arm));
    assert_eq!(refused.code, code::ARM_BUSY);
    assert_still_failed(&agent, &arms, &arm);
}

fn assert_still_failed(agent: &OneAgent, arms: &Arms, arm: &ArmId) {
    let listed = listed_arm(arms, arm);
    assert_eq!(listed.state, ArmState::Failed);
    assert!(listed.failure.is_some());
    assert!(listed.goes_on);
    assert!(agent.saved(arms).contains("- tako: Go on"));
}

const BREAKS_THE_RULE: &str = "agent_session: not an id";

fn reopened_with_an_id_that_breaks_the_rule(agent: &OneAgent, arms: Arms) -> Arms {
    let file = agent.session_file(&arms);
    drop(arms);
    let saved = fs::read_to_string(&file).unwrap();
    let changed = saved.replace("agent_session: fake-session", BREAKS_THE_RULE);
    assert_ne!(changed, saved);
    fs::write(&file, changed).unwrap();
    agent.open()
}

#[test]
fn an_agent_session_id_that_breaks_the_rule_isnt_saved() {
    let new =
        "    - expect:\n          method: session/new\n          reply: { sessionId: not an id }\n";
    let (agent, arms, arm) =
        OneAgent::crashed(Path::new(FAKE_AGENT), &format!("{LOADS}{new}{TURN}"));
    let failure = listed_arm(&arms, &arm).failure.unwrap();
    assert_eq!(
        failure.message,
        "fake sent an agent session ID that tako can't use."
    );
    assert!(agent.saved(&arms).contains("agent_session: null"));
    assert!(agent.prompts_sent().is_empty());
    agent.write_script(&format!("{LOADS}{NEW}{TURN}"));
    start_again_and_end_the_turn(&arms, &arm);
}

#[test]
fn a_failed_arm_whose_saved_id_breaks_the_rule_gets_a_new_agent_session() {
    let (agent, arms, arm) = crashed(CRASH_AFTER_AN_UPDATE);
    let worktree = listed_arm(&arms, &arm).worktree.unwrap();
    let arms = reopened_with_an_id_that_breaks_the_rule(&agent, arms);
    assert_still_failed(&agent, &arms, &arm);
    agent.write_script(&format!("{LOADS}{NEW}{TURN}"));
    start_again_and_end_the_turn(&arms, &arm);
    assert_eq!(agent.prompts_sent(), ["Fix the bug", "Fix the bug"]);
    assert_eq!(listed_arm(&arms, &arm).worktree, Some(worktree));
    assert!(agent.saved(&arms).contains("agent_session: fake-session"));
}

#[test]
fn a_stopped_arm_whose_saved_id_breaks_the_rule_keeps_its_worktree() {
    let agent = OneAgent::with_profile(
        Path::new(FAKE_AGENT),
        &format!("{LOADS}{NEW}{TURN}"),
        "attach: /bin/echo {session}\n",
    );
    let arms = agent.open();
    let arm = arms.start("fake", "Fix the bug");
    let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    let worktree = listed_arm(&arms, &arm).worktree.unwrap();
    let arms = reopened_with_an_id_that_breaks_the_rule(&agent, arms);
    let cli = arms.takod.connect_as(ClientKind::Cli);
    let refused = rpc_error(cli.attach_arm(&arm));
    assert_eq!(refused.code, code::NOT_FOUND);
    assert_eq!(
        refused.message,
        format!("{arm} has no agent session yet. Prompt it in tako first.")
    );
    assert_eq!(listed_arm(&arms, &arm).state, ArmState::Stopped);
    agent.write_script(&format!("{LOADS}{NEW}{TURN}"));
    arms.app.prompt_arm(&arm, "Add a test").unwrap();
    let started: ArmStarted = arms.next_of(method::ARM_STARTED, &arm);
    let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    assert_eq!(started.worktree, worktree);
    assert_eq!(
        transcript(&arms, &arm),
        [NEW_AGENT_SESSION, "Add a test", "Done"]
    );
}
