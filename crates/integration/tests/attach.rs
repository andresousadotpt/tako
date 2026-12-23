use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use tako::{Cli, EXIT_FAILED, EXIT_OK, attach_notice};
use tako_integration::TestTakod;
use tako_integration::arms::{Arms, FakeAgent, params, rpc_error, script_path, write_agents};
use tako_integration::git::repo_with_readme;
use tako_integration::one_agent::agent_that_changes_config_as_it_ends;
use tako_protocol::agent::PermissionMode;
use tako_protocol::arm::{ArmId, ArmStarted, ArmTurnEnded};
use tako_protocol::attach::ArmBusyData;
use tako_protocol::mode::ArmMode;
use tako_protocol::rule::NotTrustedData;
use tako_protocol::session::ArmState;
use tako_protocol::trust::{RepoTrustNotice, TrustState};
use tako_protocol::types::ClientKind;
use tako_protocol::{code, method};
use tako_testkit::TempHome;
use tempfile::TempDir;

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");
const AGENT: &str = "fake";
const SETTINGS_FILE: &str = ".claude/settings.json";
const OTHER_SETTINGS: &str = "{\"model\": \"sonnet\"}\n";

const ONE_TURN_THEN_CLOSE: &str = "steps:\n    - expect:\n          method: initialize\n          reply: { agentCapabilities: { loadSession: true, sessionCapabilities: { close: {} } } }\n    - expect: session/new\n    - expect: session/prompt\n    - end_turn\n    - expect: session/close\n";

const TWO_TURNS: &str = "steps:\n    - expect: initialize\n    - expect: session/new\n    - expect: session/prompt\n    - end_turn\n    - expect: session/prompt\n    - end_turn\n";

const CODEX_MODES: &str = "modes:\n    option: mode\n    ask: { value: read-only }\n    accept_edits: { value: workspace-write }\n";

const MODE_OPTIONS: &str = "configOptions: [{ id: mode, name: Mode, type: select, currentValue: agent, options: [{ value: read-only, name: Read }, { value: workspace-write, name: Write }] }]";

const LONG_TURN: &str = "steps:\n    - expect: initialize\n    - expect: session/new\n    - expect: session/prompt\n    - wait_for_cancel\n";

struct Attachable {
    arms: Arms,
    arm: ArmId,
    worktree: PathBuf,
    record: PathBuf,
    _folders: TempDir,
    repo: TempDir,
}

fn recording_cli(folder: &Path) -> (PathBuf, PathBuf) {
    let record = folder.join("record.txt");
    let program = folder.join("agent-cli.sh");
    let script = format!(
        "#!/bin/sh\nprintf '%s\\n%s\\n' \"$*\" \"$(pwd -P)\" > \"{}\"\n",
        record.display()
    );
    fs::write(&program, script).unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    (program, record)
}

fn start(script: &str, attach: bool) -> Attachable {
    start_with_modes(script, attach, "")
}

fn start_with_modes(script: &str, attach: bool, modes: &str) -> Attachable {
    start_with(script, attach.then_some(""), modes, &[])
}

fn start_with(
    script: &str,
    attach_fields: Option<&str>,
    profile_extra: &str,
    repo_files: &[(&str, &str)],
) -> Attachable {
    let folders = tempfile::tempdir().unwrap();
    let agent = agent_that_changes_config_as_it_ends(folders.path(), FAKE_AGENT, SETTINGS_FILE);
    let (program, record) = recording_cli(folders.path());
    let attach_lines = match attach_fields {
        Some(fields) => format!(
            "attach: {} --resume {{session}}\n{fields}",
            program.display()
        ),
        None => String::new(),
    };
    let extra = format!("{attach_lines}{profile_extra}");
    let repo = repo_with_readme("# api\n");
    for (path, text) in repo_files {
        let path = repo.path().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    let home = Arc::new(TempHome::new());
    let agents = [FakeAgent {
        name: AGENT,
        script,
        extra: &extra,
    }];
    write_agents(home.path(), &agent, &agents);
    let takod = TestTakod::start_shared(home, |config| config.shipped_agents = Vec::new());
    let arms = Arms::open(takod, &[repo.path()]);
    let arm = arms.start(AGENT, "Fix the bug");
    let started: ArmStarted = arms.next_of(method::ARM_STARTED, &arm);
    Attachable {
        arms,
        arm,
        worktree: started.worktree,
        record,
        _folders: folders,
        repo,
    }
}

fn turn_ended(attachable: &Attachable) -> ArmTurnEnded {
    attachable
        .arms
        .next_of(method::ARM_TURN_ENDED, &attachable.arm)
}

fn state_of(attachable: &Attachable) -> ArmState {
    let session = attachable
        .arms
        .app
        .get_session(&attachable.arms.session)
        .unwrap();
    session.arms[0].state
}

fn loads_the_session(worktree: &Path) -> String {
    format!(
        "steps:\n    - expect:\n          method: initialize\n          reply: {{ agentCapabilities: {{ loadSession: true }} }}\n    - expect:\n          method: session/load\n          params: {{ sessionId: fake-session, cwd: \"{}\" }}\n    - expect: session/prompt\n    - end_turn\n",
        worktree.display()
    )
}

struct Printed {
    code: u8,
    output: String,
    errors: String,
}

fn tako_attach(attachable: &Attachable) -> Printed {
    tako_attach_to(attachable, None)
}

fn tako_attach_to(attachable: &Attachable, arm: Option<&str>) -> Printed {
    let home = attachable.arms.takod.home();
    let mut input: &[u8] = b"";
    let mut output = Vec::new();
    let mut errors = Vec::new();
    let mut cli = Cli {
        home: home.to_path_buf(),
        current_folder: home.to_path_buf(),
        logs_folder: None,
        launcher: None,
        input: &mut input,
        output: &mut output,
        errors: &mut errors,
    };
    let words = [Some("attach"), Some(&attachable.arms.session.0), arm];
    let args = words.into_iter().flatten().map(OsString::from).collect();
    let code = tako::run(&mut cli, args);
    Printed {
        code,
        output: String::from_utf8(output).unwrap(),
        errors: String::from_utf8(errors).unwrap(),
    }
}

#[test]
fn tako_attach_runs_the_cli_with_the_agent_session_in_the_worktree() {
    let shown = "shown_name: Fake Agent\n";
    let attachable = start_with_modes(ONE_TURN_THEN_CLOSE, true, shown);
    turn_ended(&attachable);
    let printed = tako_attach(&attachable);
    assert_eq!(printed.code, EXIT_OK, "{}", printed.errors);
    assert!(printed.output.contains(&attach_notice("Fake Agent")));
    let record = fs::read_to_string(&attachable.record).unwrap();
    let worktree = fs::canonicalize(&attachable.worktree).unwrap();
    assert_eq!(
        record,
        format!("--resume fake-session\n{}\n", worktree.display())
    );
}

const TRUST_FIELDS: &str = "attach_trusted: -c projects={{quoted_worktree}={trust_level=\"trusted\"}}\nattach_note: Pick Yes when the CLI asks.\n";

const AGENT_SETTINGS: &str =
    "untrusted: { meta: { fake.trustWorkspace: false } }\nrepo_config: [.claude/settings.json]\n";

#[test]
fn a_trusted_repo_opens_the_cli_with_the_trusted_args_and_the_note() {
    let attachable = start_with(ONE_TURN_THEN_CLOSE, Some(TRUST_FIELDS), "", &[]);
    turn_ended(&attachable);
    let printed = tako_attach(&attachable);
    assert_eq!(printed.code, EXIT_OK, "{}", printed.errors);
    assert!(printed.output.contains("Pick Yes when the CLI asks."));
    let record = fs::read_to_string(&attachable.record).unwrap();
    let worktree = fs::canonicalize(&attachable.worktree).unwrap();
    assert_eq!(
        record,
        format!(
            "--resume fake-session -c projects={{\"{0}\"={{trust_level=\"trusted\"}}}}\n{0}\n",
            worktree.display()
        )
    );
}

fn with_agent_settings() -> Attachable {
    let settings = [(SETTINGS_FILE, "{}\n")];
    let attachable = start_with(
        ONE_TURN_THEN_CLOSE,
        Some(TRUST_FIELDS),
        AGENT_SETTINGS,
        &settings,
    );
    turn_ended(&attachable);
    attachable
}

fn trust(attachable: &Attachable) {
    let app = &attachable.arms.app;
    let folder = attachable.repo.path();
    let digest = app.get_repo_trust(folder).unwrap().digest;
    app.set_repo_trust(folder, &digest).unwrap();
}

fn assert_refused_until_you_trust_it(attachable: &Attachable) {
    let printed = tako_attach(attachable);
    assert_eq!(printed.code, EXIT_FAILED);
    assert_eq!(printed.output, "");
    let folder = attachable.repo.path().display();
    let why = format!(
        "{folder} isn't trusted in tako. Its files can run commands in the CLI, so review the repo first. Open the session in tako to do that."
    );
    assert!(printed.errors.contains(&why), "{}", printed.errors);
    assert!(!attachable.record.exists());
    assert_eq!(state_of(attachable), ArmState::Running);
}

fn write_in_the_worktree(attachable: &Attachable, path: &str) {
    let path = attachable.worktree.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, OTHER_SETTINGS).unwrap();
}

fn assert_refused_until_you_trust_the_worktree(attachable: &Attachable) {
    let printed = tako_attach(attachable);
    assert_eq!(printed.code, EXIT_FAILED);
    assert_eq!(printed.output, "");
    let why = format!(
        "The config in {}'s worktree isn't what you trusted. It can run commands in the CLI, so review it first. Open the session in tako to do that.",
        attachable.arm
    );
    assert!(printed.errors.contains(&why), "{}", printed.errors);
    assert!(!attachable.record.exists());
}

fn trust_the_worktree(attachable: &Attachable) {
    let app = &attachable.arms.app;
    let report = app.get_repo_trust(&attachable.arm).unwrap();
    assert_eq!(report.state, TrustState::Changed);
    app.set_repo_trust(&attachable.arm, &report.digest).unwrap();
}

fn assert_opens(attachable: &Attachable) {
    let printed = tako_attach(attachable);
    assert_eq!(printed.code, EXIT_OK, "{}", printed.errors);
    assert!(attachable.record.exists());
}

fn assert_opens_no_arm(attachable: &Attachable, name: &str, why: &str, listed: &[&ArmId]) {
    let printed = tako_attach_to(attachable, Some(name));
    assert_eq!(printed.code, EXIT_FAILED);
    assert!(printed.errors.contains(why), "{}", printed.errors);
    for arm in listed {
        let line = format!("  {arm} (Fake Agent, ");
        assert!(printed.errors.contains(&line), "{}", printed.errors);
    }
    assert!(!attachable.record.exists());
}

#[test]
fn tako_attach_opens_the_arm_you_name() {
    let attachable = start_with_modes(ONE_TURN_THEN_CLOSE, true, "shown_name: Fake Agent\n");
    turn_ended(&attachable);
    let (first, session) = (&attachable.arm, &attachable.arms.session);
    assert_opens_no_arm(
        &attachable,
        "writer",
        &format!("{session} has no arm named writer. Its arms:"),
        &[first],
    );
    assert_eq!(tako_attach_to(&attachable, Some(AGENT)).code, EXIT_OK);
    fs::remove_file(&attachable.record).unwrap();
    let second = attachable.arms.start(AGENT, "Test the bug fix");
    let _: ArmTurnEnded = attachable.arms.next_of(method::ARM_TURN_ENDED, &second);
    assert_opens_no_arm(
        &attachable,
        AGENT,
        &format!("{AGENT} fits 2 arms in {session}. Name one of them:"),
        &[first, &second],
    );
    assert_eq!(tako_attach_to(&attachable, Some(&second.0)).code, EXIT_OK);
    let record = fs::read_to_string(&attachable.record).unwrap();
    let worktree = record.lines().last().unwrap();
    assert!(worktree.ends_with(&second.0), "{record}");
}

#[test]
fn a_repo_you_dont_trust_keeps_the_arm_running_in_tako() {
    let attachable = with_agent_settings();
    let cli = attachable.arms.takod.connect_as(ClientKind::Cli);
    let refused = rpc_error(cli.attach_arm(&attachable.arm));
    assert_eq!(refused.code, code::NOT_TRUSTED);
    let data: NotTrustedData = refused.data_as().unwrap();
    assert_eq!(data.folder, attachable.repo.path());
    assert_refused_until_you_trust_it(&attachable);
    trust(&attachable);
    let printed = tako_attach(&attachable);
    assert_eq!(printed.code, EXIT_OK, "{}", printed.errors);
    let record = fs::read_to_string(&attachable.record).unwrap();
    assert!(record.contains("trust_level=\"trusted\""), "{record}");
}

#[test]
fn a_repo_whose_config_changed_needs_your_trust_again() {
    let attachable = with_agent_settings();
    trust(&attachable);
    fs::write(attachable.repo.path().join(SETTINGS_FILE), OTHER_SETTINGS).unwrap();
    attachable.arms.next_where(|notification| {
        notification.method == method::REPO_TRUST_CHANGED
            && params::<RepoTrustNotice>(notification).state == TrustState::Changed
    });
    assert_refused_until_you_trust_it(&attachable);
}

#[test]
fn a_changed_worktree_keeps_the_arm_running_in_tako() {
    let attachable = with_agent_settings();
    trust(&attachable);
    write_in_the_worktree(&attachable, SETTINGS_FILE);
    let cli = attachable.arms.takod.connect_as(ClientKind::Cli);
    let refused = rpc_error(cli.attach_arm(&attachable.arm));
    assert_eq!(refused.code, code::NOT_TRUSTED);
    let data: NotTrustedData = refused.data_as().unwrap();
    assert_eq!(data.folder, attachable.repo.path());
    assert_eq!(data.arm.as_ref(), Some(&attachable.arm));
    assert_refused_until_you_trust_the_worktree(&attachable);
    assert_eq!(state_of(&attachable), ArmState::Running);
    trust_the_worktree(&attachable);
    assert_opens(&attachable);
}

#[test]
fn a_worktree_that_changes_as_the_agent_session_closes_keeps_the_arm_in_tako() {
    let attachable = with_agent_settings();
    trust(&attachable);
    write_in_the_worktree(&attachable, &format!("{SETTINGS_FILE}.next"));
    assert_refused_until_you_trust_the_worktree(&attachable);
    assert!(attachable.worktree.join(SETTINGS_FILE).exists());
    assert_eq!(state_of(&attachable), ArmState::Stopped);
    let script = script_path(attachable.arms.takod.home(), AGENT);
    fs::write(script, loads_the_session(&attachable.worktree)).unwrap();
    let app = &attachable.arms.app;
    app.prompt_arm(&attachable.arm, "Go on").unwrap();
    assert_eq!(turn_ended(&attachable).stop_reason, "end_turn");
    trust_the_worktree(&attachable);
    assert_opens(&attachable);
}

#[test]
fn the_next_prompt_in_tako_loads_the_agent_session_again() {
    let attachable = start(ONE_TURN_THEN_CLOSE, true);
    turn_ended(&attachable);
    assert_eq!(tako_attach(&attachable).code, EXIT_OK);
    assert_eq!(state_of(&attachable), ArmState::Stopped);
    let home = attachable.arms.takod.home();
    fs::write(
        script_path(home, AGENT),
        loads_the_session(&attachable.worktree),
    )
    .unwrap();
    attachable
        .arms
        .app
        .prompt_arm(&attachable.arm, "Go on")
        .unwrap();
    let started: ArmStarted = attachable
        .arms
        .next_of(method::ARM_STARTED, &attachable.arm);
    assert_eq!(started.worktree, attachable.worktree);
    assert_eq!(turn_ended(&attachable).stop_reason, "end_turn");
}

#[test]
fn an_attached_arm_refuses_prompts_and_a_second_attach() {
    let attachable = start(ONE_TURN_THEN_CLOSE, true);
    turn_ended(&attachable);
    let cli = attachable.arms.takod.connect_as(ClientKind::Cli);
    cli.attach_arm(&attachable.arm).unwrap();
    assert_eq!(state_of(&attachable), ArmState::Attached);
    let refused = rpc_error(attachable.arms.app.prompt_arm(&attachable.arm, "Hi"));
    assert_eq!(refused.code, code::ARM_BUSY);
    let data: ArmBusyData = refused.data_as().unwrap();
    assert!(data.attached);
    let other = attachable.arms.takod.connect_as(ClientKind::Cli);
    let second = rpc_error(other.attach_arm(&attachable.arm));
    assert_eq!(second.code, code::ARM_BUSY);
}

#[test]
fn an_arm_in_a_turn_isnt_attached() {
    let attachable = start(LONG_TURN, true);
    let cli = attachable.arms.takod.connect_as(ClientKind::Cli);
    let refused = rpc_error(cli.attach_arm(&attachable.arm));
    assert_eq!(refused.code, code::ARM_BUSY);
    let data: ArmBusyData = refused.data_as().unwrap();
    assert!(!data.attached);
    assert_eq!(state_of(&attachable), ArmState::Running);
}

fn lists_attach(attachable: &Attachable) -> bool {
    let agents = attachable.arms.app.list_agents().unwrap().agents;
    agents
        .iter()
        .any(|agent| agent.name == AGENT && agent.attach.is_some())
}

#[test]
fn the_agent_list_says_which_profile_has_attach() {
    assert!(lists_attach(&start(ONE_TURN_THEN_CLOSE, true)));
    assert!(!lists_attach(&start(TWO_TURNS, false)));
}

#[test]
fn a_profile_with_no_attach_keeps_the_arm_in_tako() {
    let attachable = start(TWO_TURNS, false);
    turn_ended(&attachable);
    let printed = tako_attach(&attachable);
    assert_eq!(printed.code, EXIT_FAILED);
    assert!(
        printed.errors.contains("has no attach command"),
        "{}",
        printed.errors
    );
    attachable
        .arms
        .app
        .prompt_arm(&attachable.arm, "Again")
        .unwrap();
    assert_eq!(turn_ended(&attachable).stop_reason, "end_turn");
}

#[test]
fn a_reattached_arm_starts_in_the_session_mode_set_while_attached() {
    let first = format!(
        "steps:\n    - expect:\n          method: initialize\n          reply: {{ agentCapabilities: {{ loadSession: true, sessionCapabilities: {{ close: {{}} }} }} }}\n    - expect:\n          method: session/new\n          reply: {{ {MODE_OPTIONS} }}\n    - expect:\n          method: session/set_config_option\n          params: {{ value: workspace-write }}\n    - expect: session/prompt\n    - end_turn\n    - expect: session/close\n"
    );
    let attachable = start_with_modes(&first, true, CODEX_MODES);
    turn_ended(&attachable);
    let cli = attachable.arms.takod.connect_as(ClientKind::Cli);
    cli.attach_arm(&attachable.arm).unwrap();
    attachable
        .arms
        .app
        .set_session_mode(&attachable.arms.session, PermissionMode::Ask)
        .unwrap();
    cli.detach_arm(&attachable.arm).unwrap();
    let reloaded = format!(
        "steps:\n    - expect:\n          method: initialize\n          reply: {{ agentCapabilities: {{ loadSession: true }} }}\n    - expect:\n          method: session/load\n          reply: {{ {MODE_OPTIONS} }}\n    - expect:\n          method: session/set_config_option\n          params: {{ value: read-only }}\n    - expect: session/prompt\n    - end_turn\n"
    );
    fs::write(script_path(attachable.arms.takod.home(), AGENT), reloaded).unwrap();
    attachable
        .arms
        .app
        .prompt_arm(&attachable.arm, "Go on")
        .unwrap();
    let mode: ArmMode = attachable.arms.next_of(method::ARM_MODE, &attachable.arm);
    assert_eq!(mode.mode, Some(PermissionMode::Ask));
    assert_eq!(turn_ended(&attachable).stop_reason, "end_turn");
}
