use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use tako_integration::arms::{Arms, rpc_error};
use tako_integration::git::git;
use tako_integration::one_agent::{LOADS, NEW, OneAgent, TURN, listed_arm, texts};
use tako_integration::{TestTakod, WAIT};
use tako_protocol::agent::PermissionMode;
use tako_protocol::arm::{ArmFailed, ArmId, ArmStarted, ArmTurnEnded};
use tako_protocol::session::SessionInfo;
use tako_protocol::storage::RepoId;
use tako_protocol::types::{ClientKind, SessionId, SessionOpenParams};
use tako_protocol::{code, method};

mod a_folder_of_yours;
mod delete;
mod in_a_repo;
mod language_servers;
mod learning;
mod loops;
#[cfg(all(target_os = "macos", debug_assertions))]
mod save_as;
#[cfg(all(target_os = "macos", debug_assertions))]
mod your_programs;

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");
const WRITES: &str = "    - expect: session/prompt\n    - write: { path: notes.txt, text: \"one\" }\n    - text: Done\n    - end_turn\n";
const TAKES_EXTRA_FOLDERS: &str = "steps:\n    - expect:\n          method: initialize\n          reply: { agentCapabilities: { loadSession: true, sessionCapabilities: { additionalDirectories: {} } } }\n";

fn agent(turns: &str) -> OneAgent {
    OneAgent::new(Path::new(FAKE_AGENT), &format!("{LOADS}{NEW}{turns}"))
}

fn goes_on(agent: &OneAgent, turns: &str) {
    agent.write_script(&format!("{LOADS}    - expect: session/load\n{turns}"));
}

fn start_again(agent: &OneAgent, session: &SessionId) -> Arms {
    let takod = TestTakod::start_shared(Arc::clone(&agent.home), |config| {
        config.shipped_agents = Vec::new();
    });
    let app = takod.connect_as(ClientKind::App);
    Arms {
        takod,
        app,
        session: session.clone(),
    }
}

fn folder_of(agent: &OneAgent, session: &SessionId) -> PathBuf {
    agent.home.path().join("scratch").join(&session.0)
}

fn info(arms: &Arms) -> SessionInfo {
    arms.app.get_session(&arms.session).unwrap()
}

fn repo_of(arms: &Arms, folder: &Path) -> RepoId {
    let started = Instant::now();
    loop {
        let repos = info(arms).repos;
        if let Some(found) = repos.into_iter().find(|repo| repo.folder == folder) {
            return found.repo;
        }
        assert!(started.elapsed() < WAIT, "no repo ID in time");
        thread::sleep(Duration::from_millis(20));
    }
}

fn turn_ends(arms: &Arms, arm: &ArmId) {
    let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, arm);
}

fn start_and_end_the_turn(arms: &Arms) -> ArmId {
    let arm = arms.start("fake", "Plan a trip");
    turn_ends(arms, &arm);
    arm
}

#[test]
fn a_session_with_no_folder_gets_a_scratch_folder_of_its_own() {
    let agent = agent(TURN);
    let arms = agent.open_in(&[]);
    let folder = folder_of(&agent, &arms.session);
    let mode = fs::metadata(&folder).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o700);
    let shown = info(&arms);
    assert_eq!(shown.folders, std::slice::from_ref(&folder));
    assert_eq!(shown.scratch, Some(folder.clone()));
    assert_eq!(shown.mode, PermissionMode::AcceptEdits);
    assert_eq!(shown.only_reads, None);

    let app = arms.takod.connect_as(ClientKind::App);
    let no_folder = SessionOpenParams {
        folders: Vec::new(),
        model: None,
        new: false,
    };
    let second = app.open_session_with(&no_folder).unwrap();
    assert_ne!(second.session, arms.session);
    let listed = app.list_sessions().unwrap().sessions;
    assert_eq!(listed[0].scratch, second.scratch);
    assert_eq!(listed[1].scratch, Some(folder));
    assert_eq!(second.scratch, Some(folder_of(&agent, &second.session)));
    let in_yours = app.open_session(vec![agent.repo.path().to_path_buf()]);
    assert_eq!(in_yours.unwrap().scratch, None);
    assert_eq!(app.list_sessions().unwrap().sessions[0].scratch, None);
}

#[test]
fn an_arm_writes_in_the_scratch_folder() {
    let agent = agent(WRITES);
    let arms = agent.open_in(&[]);
    let folder = folder_of(&agent, &arms.session);
    let arm = arms.start("fake", "Plan a trip");
    let started: ArmStarted = arms.next_of(method::ARM_STARTED, &arm);
    turn_ends(&arms, &arm);
    assert_eq!(started.folder, folder);
    assert_eq!(fs::read(folder.join("notes.txt")).unwrap(), b"one");
    let listed = listed_arm(&arms, &arm);
    assert_eq!(listed.your_folder, Some(folder));
    assert_eq!((listed.worktree, listed.branch), (None, None));
    let thread = texts(&arms.app.arm_history(&arm).unwrap().updates);
    assert_eq!(thread, ["Plan a trip", "Done"]);
}

#[test]
fn an_arm_goes_on_there_after_takod_starts_again() {
    let agent = agent(WRITES);
    let arms = agent.open_in(&[]);
    let session = arms.session.clone();
    let arm = start_and_end_the_turn(&arms);
    drop(arms);
    goes_on(&agent, TURN);
    let arms = start_again(&agent, &session);
    let folder = folder_of(&agent, &session);
    assert_eq!(info(&arms).scratch, Some(folder.clone()));
    assert_eq!(info(&arms).mode, PermissionMode::AcceptEdits);
    arms.app.prompt_arm(&arm, "Go on").unwrap();
    let started: ArmStarted = arms.next_of(method::ARM_STARTED, &arm);
    turn_ends(&arms, &arm);
    assert_eq!(started.folder, folder);
    assert_eq!(fs::read(folder.join("notes.txt")).unwrap(), b"one");
}

#[test]
fn an_arm_goes_on_when_the_scratch_folder_is_gone() {
    let agent = agent(WRITES);
    let arms = agent.open_in(&[]);
    let session = arms.session.clone();
    let arm = start_and_end_the_turn(&arms);
    drop(arms);
    let folder = folder_of(&agent, &session);
    fs::remove_dir_all(folder.parent().unwrap()).unwrap();
    goes_on(&agent, WRITES);
    let arms = start_again(&agent, &session);
    arms.app.prompt_arm(&arm, "Go on").unwrap();
    turn_ends(&arms, &arm);
    assert_eq!(fs::read(folder.join("notes.txt")).unwrap(), b"one");

    fs::remove_dir_all(&folder).unwrap();
    agent.write_script(&format!("{LOADS}{NEW}{WRITES}"));
    start_and_end_the_turn(&arms);
    assert_eq!(fs::read(folder.join("notes.txt")).unwrap(), b"one");
}

#[test]
fn nothing_goes_through_a_link_in_place_of_the_scratch_folder() {
    let agent = agent(WRITES);
    let arms = agent.open_in(&[]);
    let session = arms.session.clone();
    let arm = start_and_end_the_turn(&arms);
    drop(arms);
    let (folder, yours) = (folder_of(&agent, &session), tempfile::tempdir().unwrap());
    fs::remove_dir_all(&folder).unwrap();
    symlink(yours.path(), &folder).unwrap();
    goes_on(&agent, WRITES);
    let sent = agent.prompts_sent();
    let arms = start_again(&agent, &session);
    let new = arms.params(None, "fake", "Plan a trip");
    assert_eq!(rpc_error(arms.app.start_arm(&new)).code, code::BAD_FOLDER);
    let refused = arms.app.prompt_arm(&arm, "Go on");
    assert_eq!(rpc_error(refused).code, code::BAD_FOLDER);
    assert_eq!(agent.prompts_sent(), sent);
    assert_eq!(fs::read_dir(yours.path()).unwrap().count(), 0);
}

#[test]
fn a_new_arm_works_in_the_folder_you_add_and_uses_both() {
    let agent = agent("");
    let arms = agent.open_in(&[]);
    let scratch = folder_of(&agent, &arms.session);
    let repo = agent.repo.path().to_path_buf();
    arms.app.add_folder(&arms.session, repo.clone()).unwrap();
    let id = repo_of(&arms, &repo);
    let shown = info(&arms);
    assert_eq!(shown.folders, [scratch.clone(), repo.clone()]);
    assert_eq!(shown.scratch, Some(scratch.clone()));
    assert_eq!(shown.mode, PermissionMode::AcceptEdits);

    let in_both = format!(
        "{TAKES_EXTRA_FOLDERS}{NEW}    - expect: session/prompt\n    - write: {{ path: here.txt, text: \"one\" }}\n    - write: {{ path: \"{}\", text: \"two\" }}\n    - end_turn\n",
        scratch.join("there.txt").display()
    );
    agent.write_script(&in_both);
    let arm = start_and_end_the_turn(&arms);
    let listed = listed_arm(&arms, &arm);
    assert_eq!(listed.repo, id);
    let worktree = listed.worktree.unwrap();
    assert_eq!(fs::read(worktree.join("here.txt")).unwrap(), b"one");
    assert_eq!(fs::read(scratch.join("there.txt")).unwrap(), b"two");

    agent.write_script(&format!("{LOADS}{NEW}{WRITES}"));
    let in_scratch = arms.start_in(Some(repo_of(&arms, &scratch)), "fake", "Plan a trip");
    turn_ends(&arms, &in_scratch);
    assert_eq!(fs::read(scratch.join("notes.txt")).unwrap(), b"one");
}

#[test]
fn a_plain_folder_you_add_moves_the_session_to_ask() {
    let agent = agent(TURN);
    let arms = agent.open_in(&[]);
    let yours = tempfile::tempdir().unwrap();
    arms.app
        .add_folder(&arms.session, yours.path().to_path_buf())
        .unwrap();
    assert_eq!(info(&arms).mode, PermissionMode::Ask);
    assert_eq!(info(&arms).only_reads, None);
}

#[test]
fn another_scratch_folder_is_read_only() {
    let agent = agent(TURN);
    let arms = agent.open_in(&[]);
    let folder = folder_of(&agent, &arms.session);
    let app = arms.takod.connect_as(ClientKind::App);
    let other = app.open_new_session(vec![folder.clone()], None).unwrap();
    let shown = app.get_session(&other.session).unwrap();
    assert_eq!(shown.mode, PermissionMode::ReadOnly);
    assert_eq!(shown.only_reads.unwrap().folder, folder);
    assert_eq!(shown.scratch, None);
}

#[test]
fn the_config_in_a_scratch_folder_needs_your_trust() {
    let agent = agent(TURN);
    let arms = agent.open_in(&[]);
    let folder = folder_of(&agent, &arms.session);
    fs::create_dir(folder.join(".agents")).unwrap();
    let servers = r#"{"mcpServers": {"notes": {"command": "notes"}}}"#;
    fs::write(folder.join(".agents/mcp.json"), servers).unwrap();
    let arm = arms.start("fake", "Plan a trip");
    let failed: ArmFailed = arms.next_of(method::ARM_FAILED, &arm);
    assert_eq!(failed.code, code::NOT_TRUSTED);
    assert!(agent.prompts_sent().is_empty());
}
