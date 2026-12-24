use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::thread;

use serde_json::json;
use tako_integration::arms::{Arms, params, rpc_error};
use tako_integration::git::git;
use tako_integration::next_request;
use tako_integration::one_agent::{LOADS, NEW, OneAgent, TURN, listed_arm, listed_session, texts};
use tako_protocol::arm::{ArmFailed, ArmId, ArmStarted, ArmTurnEnded};
use tako_protocol::ask::{ErrorAskParams, ErrorSource, ShownError};
use tako_protocol::session::{ArmState, SessionDeleteParams, SessionInfo};
use tako_protocol::types::{ClientKind, NotFoundData, WaitsFor};
use tako_protocol::{Outcome, code, method};

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");

struct ReadOnly(PathBuf);

impl ReadOnly {
    fn make(folder: &Path) -> ReadOnly {
        set_mode(folder, 0o555);
        ReadOnly(folder.to_path_buf())
    }
}

impl Drop for ReadOnly {
    fn drop(&mut self) {
        set_mode(&self.0, 0o755);
    }
}

fn set_mode(folder: &Path, mode: u32) {
    fs::set_permissions(folder, fs::Permissions::from_mode(mode)).unwrap();
}

fn agent() -> OneAgent {
    OneAgent::new(Path::new(FAKE_AGENT), &format!("{LOADS}{NEW}{TURN}"))
}

fn worktrees_folder(agent: &OneAgent) -> PathBuf {
    let folder = agent.home.path().join("worktrees");
    fs::create_dir_all(&folder).unwrap();
    folder
}

fn fail_to_start(arms: &Arms) -> (ArmId, ArmFailed) {
    let arm = arms.start("fake", "Fix the bug");
    let failed = arms.next_of(method::ARM_FAILED, &arm);
    (arm, failed)
}

fn start_and_end_the_turn(arms: &Arms) -> ArmStarted {
    let arm = arms.start("fake", "Fix the bug");
    let started = arms.next_of(method::ARM_STARTED, &arm);
    let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    started
}

fn with_an_arm_that_failed() -> (OneAgent, Arms, ArmId, ArmFailed) {
    let agent = agent();
    let arms = agent.open();
    let read_only = ReadOnly::make(&worktrees_folder(&agent));
    let (arm, failed) = fail_to_start(&arms);
    drop(read_only);
    (agent, arms, arm, failed)
}

fn assert_failed_with_no_worktree(arms: &Arms, arm: &ArmId, failed: &ArmFailed) {
    let listed = listed_arm(arms, arm);
    assert_eq!(listed.state, ArmState::Failed);
    assert_eq!(listed.failure.as_ref(), Some(failed));
    assert_eq!(listed.worktree, None);
    assert_eq!(listed.branch, None);
    assert!(listed.goes_on);
    assert_eq!(listed_session(arms).waits_for, Some(WaitsFor::Failed));
}

fn branches(agent: &OneAgent) -> String {
    git(agent.repo.path(), &["branch", "--list", "tako/*"])
}

fn delete(arms: &Arms) {
    let params = SessionDeleteParams {
        session: arms.session.clone(),
        discard: Vec::new(),
        delete_anyway: Vec::new(),
        end_terminals: Vec::new(),
    };
    arms.app.delete_session(&params).unwrap();
    assert!(arms.app.list_sessions().unwrap().sessions.is_empty());
}

#[test]
fn an_arm_that_gets_no_worktree_is_a_failed_arm_of_its_session() {
    let agent = agent();
    let arms = agent.open();
    let folder = worktrees_folder(&agent);
    let _read_only = ReadOnly::make(&folder);
    let arm = arms.start("fake", "Fix the bug");
    let mut seen = arms.until(|notification| notification.method == method::ARM_FAILED);
    let failed: ArmFailed = params(&seen.pop().unwrap());
    let mut sessions = seen
        .iter()
        .filter(|notification| notification.method == method::SESSION_CHANGED)
        .map(params::<SessionInfo>);
    let is_listed = |session: SessionInfo| session.arms.iter().any(|listed| listed.arm == arm);
    assert!(sessions.any(is_listed));
    let start = format!(
        "Can't create the worktree: Can't create {}",
        folder.display()
    );
    assert!(failed.message.starts_with(&start), "{}", failed.message);
    assert_failed_with_no_worktree(&arms, &arm, &failed);
    let updates = arms.app.arm_history(&arm).unwrap().updates;
    assert_eq!(texts(&updates), ["Fix the bug"]);
}

#[test]
fn a_worktree_git_cant_add_shows_gits_message_and_leaves_no_branch() {
    let agent = agent();
    let arms = agent.open();
    let first = start_and_end_the_turn(&arms);
    let before = branches(&agent);
    let read_only = ReadOnly::make(first.worktree.parent().unwrap());
    let (arm, failed) = fail_to_start(&arms);
    assert!(failed.message.contains("fatal: "), "{}", failed.message);
    assert_failed_with_no_worktree(&arms, &arm, &failed);
    assert_eq!(branches(&agent), before);
    drop(read_only);
    arms.app.start_arm_again(&arm).unwrap();
    let started: ArmStarted = arms.next_of(method::ARM_STARTED, &arm);
    assert!(started.worktree.join("README.md").is_file());
}

#[test]
fn a_failed_arm_with_no_worktree_is_still_there_after_takod_restarts() {
    let (agent, arms, arm, failed) = with_an_arm_that_failed();
    drop(arms);
    let arms = agent.open();
    assert_failed_with_no_worktree(&arms, &arm, &failed);
    assert!(arms.app.arm_history(&arm).unwrap().lost);
}

#[test]
fn start_again_creates_the_worktree_and_sends_your_prompt() {
    let (agent, arms, arm, _) = with_an_arm_that_failed();
    drop(arms);
    let arms = agent.open();
    arms.app.start_arm_again(&arm).unwrap();
    let started: ArmStarted = arms.next_of(method::ARM_STARTED, &arm);
    let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    assert_eq!(agent.prompts_sent(), ["Fix the bug"]);
    let listed = listed_arm(&arms, &arm);
    assert_eq!(listed.state, ArmState::Running);
    assert_eq!(listed.failure, None);
    assert_eq!(listed.worktree.as_ref(), Some(&started.worktree));
    assert_eq!(listed.branch, Some(format!("tako/{}/{arm}", arms.session)));
    let updates = arms.app.arm_history(&arm).unwrap().updates;
    assert_eq!(texts(&updates), ["Fix the bug", "Done"]);
    let session = arms.app.get_session(&arms.session).unwrap();
    assert_eq!(session.arms.len(), 1);
}

#[test]
fn start_again_fails_again_while_the_folder_is_read_only() {
    let (agent, arms, arm, _) = with_an_arm_that_failed();
    let _read_only = ReadOnly::make(&worktrees_folder(&agent));
    arms.app.start_arm_again(&arm).unwrap();
    let failed: ArmFailed = arms.next_of(method::ARM_FAILED, &arm);
    assert_failed_with_no_worktree(&arms, &arm, &failed);
    let saved = agent.saved(&arms);
    assert_eq!(saved.matches("- Fix the bug").count(), 1, "{saved}");
}

#[test]
fn a_new_prompt_starts_the_arm_and_goes_after_the_first_one() {
    let (agent, arms, arm, _) = with_an_arm_that_failed();
    agent.write_script(&format!("{LOADS}{NEW}{TURN}{TURN}"));
    arms.app.prompt_arm(&arm, "Add a test").unwrap();
    let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    assert_eq!(agent.prompts_sent(), ["Fix the bug", "Add a test"]);
}

#[test]
fn a_session_with_an_arm_that_has_no_worktree_can_be_deleted() {
    let (_agent, arms, _, _) = with_an_arm_that_failed();
    delete(&arms);
}

#[test]
fn deleting_the_session_still_removes_the_worktrees_of_the_other_arms() {
    let agent = agent();
    let arms = agent.open();
    let first = start_and_end_the_turn(&arms);
    let read_only = ReadOnly::make(first.worktree.parent().unwrap());
    fail_to_start(&arms);
    drop(read_only);
    delete(&arms);
    assert!(!first.worktree.exists());
    assert_eq!(branches(&agent), "");
}

#[test]
fn stopping_the_arm_clears_its_error() {
    let (_agent, arms, arm, _) = with_an_arm_that_failed();
    arms.app.stop_arm(&arm).unwrap();
    let listed = listed_arm(&arms, &arm);
    assert_eq!(listed.state, ArmState::Stopped);
    assert_eq!(listed.failure, None);
}

#[test]
fn the_changes_leave_the_arm_out() {
    let agent = agent();
    let arms = agent.open();
    let first = start_and_end_the_turn(&arms);
    let read_only = ReadOnly::make(first.worktree.parent().unwrap());
    fail_to_start(&arms);
    drop(read_only);
    let watched = arms
        .app
        .watch_worktrees(Some(&arms.session))
        .unwrap()
        .worktrees;
    let listed: Vec<&PathBuf> = watched.iter().map(|worktree| &worktree.worktree).collect();
    assert_eq!(listed, [&first.worktree]);
}

#[test]
fn another_arm_cant_join_a_worktree_that_isnt_there() {
    let (_agent, arms, arm, _) = with_an_arm_that_failed();
    let mut joins = arms.params(None, "fake", "Review it");
    joins.worktree_of = Some(arm.clone());
    let refused = rpc_error(arms.app.start_arm(&joins));
    assert_eq!(refused.code, code::NOT_FOUND);
    assert_eq!(refused.message, format!("{arm} has no worktree."));
    assert_eq!(refused.data_as::<NotFoundData>().unwrap().kind, "worktree");
}

#[test]
fn the_cli_doesnt_open_an_arm_with_no_worktree() {
    let agent = OneAgent::with_profile(
        Path::new(FAKE_AGENT),
        &format!("{LOADS}{NEW}{TURN}"),
        "attach: /bin/echo {session}\n",
    );
    let arms = agent.open();
    let _read_only = ReadOnly::make(&worktrees_folder(&agent));
    let (arm, failed) = fail_to_start(&arms);
    let cli = arms.takod.connect_as(ClientKind::Cli);
    rpc_error(cli.attach_arm(&arm));
    assert_failed_with_no_worktree(&arms, &arm, &failed);
}

#[test]
fn ask_an_agent_gets_the_message() {
    let (_agent, arms, arm, failed) = with_an_arm_that_failed();
    let asked = ErrorAskParams {
        source: ErrorSource::Arm { arm: arm.clone() },
        shown: ShownError {
            message: failed.message.clone(),
            output: String::new(),
            at: failed.at.clone(),
        },
        folder: None,
    };
    let client = arms.takod.connect_as(ClientKind::Test);
    let asking = thread::spawn(move || client.ask_about_error(&asked).unwrap());
    let show = next_request(&arms.app);
    arms.app
        .respond(show.id, Outcome::Success(json!({})))
        .unwrap();
    let opened = asking.join().unwrap();
    let session = arms.app.get_session(&opened.session).unwrap();
    let text = session.first_message.unwrap().text;
    assert!(text.contains(&format!("The arm “{arm}” failed.")), "{text}");
    assert!(text.contains("Can't create the worktree"), "{text}");
}
