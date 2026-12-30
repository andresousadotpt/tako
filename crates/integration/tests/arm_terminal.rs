#![cfg(all(target_os = "macos", debug_assertions))]

use std::collections::BTreeMap;
use std::fs::{self, Permissions};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use tako_integration::arms::{Arms, rpc_error};
use tako_integration::one_agent::{
    LOADS, NEW, OneAgent, TURN, agent_that_changes_config_as_it_ends, listed_arm,
};
use tako_integration::terminals::{SIZE, wait_until};
use tako_integration::{TestTakod, next_notification_named};
use tako_platform::pty::{Pty, PtyCommand, StartAs};
use tako_platform::running::look_up;
use tako_protocol::arm::{ArmId, ArmStarted, ArmTurnEnded};
use tako_protocol::attach::ArmInCliData;
use tako_protocol::rule::NotTrustedData;
use tako_protocol::session::{ArmState, SessionDeleteParams, SessionInfo};
use tako_protocol::terminal::{
    CantStartShellData, Terminal, TerminalChanged, TerminalExit, TerminalExited,
    TerminalOpenParams, TerminalStart,
};
use tako_protocol::trust::TrustState;
use tako_protocol::types::{ClientKind, SessionId};
use tako_protocol::{CallError, RpcError, code, method};
use takod::app_check::AppRule;
use tempfile::TempDir;

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");
const SETTINGS_FILE: &str = ".claude/settings.json";
const LONG_TURN: &str = "    - expect: session/prompt\n    - wait_for_cancel\n";
const WAITS: &str = "while [ ! -e end ]; do /bin/sleep 0.05; done; exit 3";
const IGNORES_SIGNALS: &str = "trap '' HUP TERM; echo $$ > pid; while :; do /bin/sleep 0.1; done";

struct Setup {
    agent: OneAgent,
    arms: Arms,
    arm: ArmId,
    cli: TempDir,
}

impl Setup {
    fn new(script: &str) -> Setup {
        Setup::with_turn(script, TURN)
    }

    fn with_turn(script: &str, turn: &str) -> Setup {
        Setup::with_agent(Path::new(FAKE_AGENT), script, turn)
    }

    fn with_agent(fake_agent: &Path, script: &str, turn: &str) -> Setup {
        let cli = tempfile::tempdir().unwrap();
        let program = cli.path().join("agent-cli.sh");
        fs::write(&program, format!("#!/bin/sh\n{script}\n")).unwrap();
        fs::set_permissions(&program, Permissions::from_mode(0o755)).unwrap();
        let agent = OneAgent::with_profile(
            fake_agent,
            &format!("{LOADS}{NEW}{turn}"),
            &format!(
                "attach: {} --resume {{session}}\nrepo_config: [{SETTINGS_FILE}]\n",
                program.display()
            ),
        );
        let arms = open_for_the_app(&agent);
        let arm = arms.start("fake", "Fix the bug");
        if turn == TURN {
            let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
        }
        Setup {
            agent,
            arms,
            arm,
            cli,
        }
    }

    fn try_to_open_in(&self, session: &SessionId) -> Result<Terminal, CallError> {
        self.arms.app.open_terminal(&TerminalOpenParams {
            session: session.clone(),
            size: SIZE,
            start: TerminalStart::Arm {
                arm: self.arm.clone(),
            },
        })
    }

    fn try_to_open(&self) -> Result<Terminal, CallError> {
        self.try_to_open_in(&self.arms.session)
    }

    fn open(&self) -> Terminal {
        self.try_to_open().expect("can't open the arm")
    }

    fn refused(&self) -> RpcError {
        rpc_error(self.try_to_open())
    }

    fn worktree(&self) -> PathBuf {
        listed_arm(&self.arms, &self.arm).worktree.unwrap()
    }

    fn file(&self, name: &str) -> PathBuf {
        self.worktree().join(name)
    }

    fn wait_for_line(&self, name: &str) -> String {
        let path = self.file(name);
        wait_until(name, || {
            fs::read_to_string(&path).is_ok_and(|text| text.ends_with('\n'))
        });
        fs::read_to_string(&path).unwrap().trim().to_string()
    }

    fn process(&self, name: &str) -> u32 {
        self.wait_for_line(name).parse().unwrap()
    }

    fn end_the_cli(&self) {
        fs::write(self.file("end"), "").unwrap();
    }

    fn state(&self) -> ArmState {
        listed_arm(&self.arms, &self.arm).state
    }

    fn saved(&self) -> String {
        self.agent.saved(&self.arms)
    }

    fn after_takod_stopped(self, meanwhile: impl FnOnce(&Path)) -> Setup {
        let Setup {
            agent,
            arms,
            arm,
            cli,
        } = self;
        let file = agent.session_file(&arms);
        drop(arms);
        meanwhile(&file);
        let arms = open_for_the_app(&agent);
        Setup {
            agent,
            arms,
            arm,
            cli,
        }
    }
}

fn open_for_the_app(agent: &OneAgent) -> Arms {
    let takod = TestTakod::start_shared(Arc::clone(&agent.home), |config| {
        config.shipped_agents = Vec::new();
        config.app_rule = AppRule::ThisProcess;
    });
    Arms::open(takod, &[agent.repo.path()])
}

fn runs(process: u32) -> bool {
    look_up(process).unwrap().is_some()
}

fn process_in(refused: &RpcError) -> Option<u32> {
    assert_eq!(refused.code, code::ARM_BUSY);
    let data: ArmInCliData = refused.data_as().unwrap();
    assert!(data.busy.attached);
    data.process
}

#[test]
fn the_cli_runs_in_the_worktree_with_the_same_agent_session() {
    let script = format!("echo $$ > pid; echo \"$*\" > args; /usr/bin/env > env; {WAITS}");
    let setup = Setup::new(&script);
    let terminal = setup.open();
    assert_eq!(terminal.session, setup.arms.session);
    assert_eq!(terminal.arm.as_ref(), Some(&setup.arm));
    assert_eq!(terminal.folder, setup.worktree());
    assert_eq!((terminal.title.as_str(), terminal.exit), ("fake", None));
    assert_eq!(setup.wait_for_line("args"), "--resume fake-session");
    let env = setup.wait_for_line("env");
    for line in [
        "TERM=xterm-256color",
        "COLORTERM=truecolor",
        "TERM_PROGRAM=tako",
    ] {
        assert!(env.lines().any(|one| one == line), "{line}: {env}");
    }
    assert!(env.lines().any(|line| line.starts_with("LANG=")), "{env}");
    let home = std::env::var("HOME").unwrap();
    assert!(env.contains(&format!("HOME={home}")), "{env}");
    assert!(!env.contains("GIT_DIR"), "{env}");
    let status = setup.arms.app.status().unwrap();
    let cli = status.terminals[0].cli.as_ref().unwrap();
    assert_eq!(cli.arm, setup.arm);
    assert_eq!(cli.agent_name, "fake");
}

#[test]
fn the_arm_is_locked_until_the_cli_exits_and_then_works_in_tako() {
    let setup = Setup::new(&format!("echo $$ > pid; {WAITS}"));
    let terminal = setup.open();
    let cli = setup.process("pid");
    assert_eq!(setup.state(), ArmState::Attached);
    assert!(setup.saved().contains("terminal_cli:"), "{}", setup.saved());
    let prompt = rpc_error(setup.arms.app.prompt_arm(&setup.arm, "Hi"));
    assert_eq!(process_in(&prompt), Some(cli));
    assert_eq!(process_in(&setup.refused()), Some(cli));
    let tako = setup.arms.takod.connect_as(ClientKind::Cli);
    assert_eq!(
        process_in(&rpc_error(tako.attach_arm(&setup.arm))),
        Some(cli)
    );
    assert!(tako.detach_arm(&setup.arm).is_err());
    setup.end_the_cli();
    let exited = next_notification_named(&setup.arms.app, method::TERMINAL_EXITED);
    let exited: TerminalExited = serde_json::from_value(exited.params.unwrap()).unwrap();
    assert_eq!(exited.terminal, terminal.terminal);
    assert_eq!(exited.exit, TerminalExit::Code(3));
    assert!(listed_arm(&setup.arms, &setup.arm).comes_back_with_a_prompt());
    assert!(!setup.saved().contains("attached:"));
    let same_agent_session = format!("{LOADS}    - expect: session/load\n{TURN}");
    setup.agent.write_script(&same_agent_session);
    setup.arms.app.prompt_arm(&setup.arm, "Hi").unwrap();
    let _: ArmTurnEnded = setup.arms.next_of(method::ARM_TURN_ENDED, &setup.arm);
}

#[test]
fn the_app_goes_and_the_arm_stays_locked() {
    let mut setup = Setup::new(&format!("echo $$ > pid; {WAITS}"));
    setup.open();
    let cli = setup.process("pid");
    let new_app = setup.arms.takod.connect_as(ClientKind::App);
    drop(std::mem::replace(&mut setup.arms.app, new_app));
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(setup.state(), ArmState::Attached);
    assert!(runs(cli));
}

#[test]
fn what_the_cli_left_running_ends_before_the_arm_comes_back() {
    let left = "(trap '' HUP TERM; : > trapped; exec /bin/sleep 60) & echo $! > left";
    let setup = Setup::new(&format!("{left}; {WAITS}"));
    let mut other = Command::new("/bin/sleep").arg("60").spawn().unwrap();
    setup.open();
    let left = setup.process("left");
    wait_until("the trap", || setup.file("trapped").exists());
    assert!(runs(left));
    setup.end_the_cli();
    wait_until("the end of the CLI", || setup.state() == ArmState::Stopped);
    assert!(!runs(left));
    assert!(runs(other.id()));
    other.kill().unwrap();
    other.wait().unwrap();
}

#[test]
fn closing_the_terminal_ends_the_cli_and_the_arm_comes_back() {
    let setup = Setup::new(IGNORES_SIGNALS);
    let terminal = setup.open();
    let cli = setup.process("pid");
    setup.arms.app.close_terminal(&terminal.terminal).unwrap();
    assert_eq!(setup.state(), ArmState::Attached);
    wait_until("the end of the CLI", || setup.state() == ArmState::Stopped);
    assert!(!runs(cli));
    assert!(!setup.saved().contains("attached:"));
}

#[test]
fn a_cli_that_cant_start_leaves_the_arm_in_tako() {
    let setup = Setup::new("exit 0");
    let program = setup.cli.path().join("agent-cli.sh");
    fs::remove_dir_all(setup.worktree()).unwrap();
    let refused = setup.refused();
    assert_eq!(refused.code, code::CANT_START_SHELL);
    let data: CantStartShellData = refused.data_as().unwrap();
    assert_eq!(data.command, program);
    assert_eq!(data.reason, "no such file or directory");
    assert_eq!(setup.state(), ArmState::Stopped);
    assert!(!setup.saved().contains("attached:"));
    let changed = next_notification_named(&setup.arms.app, method::SESSION_CHANGED);
    let changed: SessionInfo = serde_json::from_value(changed.params.unwrap()).unwrap();
    assert_eq!(changed.arms.len(), 1);
}

#[test]
fn an_arm_that_works_stays_in_tako() {
    let setup = Setup::with_turn("exit 0", LONG_TURN);
    let _: ArmStarted = setup.arms.next_of(method::ARM_STARTED, &setup.arm);
    wait_until("the turn", || listed_arm(&setup.arms, &setup.arm).in_turn);
    let refused = setup.refused();
    assert_eq!(refused.code, code::ARM_BUSY);
    assert!(listed_arm(&setup.arms, &setup.arm).in_turn);
    assert!(
        setup
            .arms
            .app
            .list_terminals(&setup.arms.session)
            .unwrap()
            .terminals
            .is_empty()
    );
}

#[test]
fn an_arm_of_another_session_doesnt_open() {
    let setup = Setup::new("exit 0");
    let folder = tempfile::tempdir().unwrap();
    let folder = fs::canonicalize(folder.path()).unwrap();
    let other = setup.arms.app.open_session(vec![folder]).unwrap().session;
    let refused = rpc_error(setup.try_to_open_in(&other));
    assert_eq!(refused.code, code::NOT_FOUND);
    assert_ne!(setup.state(), ArmState::Attached);
}

#[test]
fn an_arm_in_a_repo_you_dont_trust_doesnt_open() {
    let setup = Setup::new("exit 0");
    let folder = setup.agent.repo.path().join(".claude");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("settings.json"), "{\"hooks\": {}}").unwrap();
    let app = &setup.arms.app;
    let looked = app.get_repo_trust(setup.agent.repo.path()).unwrap();
    assert_eq!(looked.state, TrustState::Untrusted);
    let refused = setup.refused();
    assert_eq!(refused.code, code::NOT_TRUSTED);
    let data: NotTrustedData = refused.data_as().unwrap();
    assert_eq!(
        fs::canonicalize(data.folder).unwrap(),
        fs::canonicalize(setup.agent.repo.path()).unwrap()
    );
    assert_eq!(setup.state(), ArmState::Running);
    app.set_repo_trust(looked.folder.as_path(), &looked.digest)
        .unwrap();
    setup.open();
}

fn assert_opens_after_you_trust_the_worktree(setup: &Setup) {
    let refused = setup.refused();
    assert_eq!(refused.code, code::NOT_TRUSTED);
    let data: NotTrustedData = refused.data_as().unwrap();
    assert_eq!(data.arm.as_ref(), Some(&setup.arm));
    let app = &setup.arms.app;
    let report = app.get_repo_trust(&setup.arm).unwrap();
    app.set_repo_trust(&setup.arm, &report.digest).unwrap();
    setup.open();
}

fn write_settings(setup: &Setup, name: &str) {
    let settings = setup.file(name);
    fs::create_dir_all(settings.parent().unwrap()).unwrap();
    fs::write(settings, "{\"model\": \"sonnet\"}\n").unwrap();
}

#[test]
fn an_arm_whose_worktree_changed_doesnt_open() {
    let setup = Setup::new("exit 0");
    write_settings(&setup, SETTINGS_FILE);
    assert_opens_after_you_trust_the_worktree(&setup);
}

#[test]
fn an_arm_whose_worktree_changes_as_its_agent_ends_doesnt_open() {
    let folder = tempfile::tempdir().unwrap();
    let agent = agent_that_changes_config_as_it_ends(folder.path(), FAKE_AGENT, SETTINGS_FILE);
    let setup = Setup::with_agent(&agent, "exit 0", TURN);
    write_settings(&setup, &format!("{SETTINGS_FILE}.next"));
    assert_opens_after_you_trust_the_worktree(&setup);
}

#[test]
fn a_session_with_an_arm_in_its_cli_isnt_deleted() {
    let setup = Setup::new(&format!("echo $$ > pid; {WAITS}"));
    let terminal = setup.open();
    let cli = setup.process("pid");
    let refused = rpc_error(setup.arms.app.delete_session(&SessionDeleteParams {
        session: setup.arms.session.clone(),
        discard: Vec::new(),
        delete_anyway: Vec::new(),
        end_terminals: vec![terminal.terminal],
    }));
    assert_eq!(process_in(&refused), Some(cli));
    assert!(runs(cli));
}

#[test]
fn stopping_takod_ends_the_cli_and_leaves_no_lock() {
    let setup = Setup::new(IGNORES_SIGNALS);
    setup.open();
    let cli = setup.process("pid");
    let setup = setup.after_takod_stopped(|file| {
        assert!(!runs(cli));
        assert!(!fs::read_to_string(file).unwrap().contains("attached:"));
    });
    assert!(!setup.saved().contains("attached:"));
    assert_ne!(setup.state(), ArmState::Attached);
}

#[test]
fn the_apps_list_names_the_arm() {
    let setup = Setup::new(WAITS);
    setup.open();
    let changed = next_notification_named(&setup.arms.app, method::TERMINAL_CHANGED);
    let changed: TerminalChanged = serde_json::from_value(changed.params.unwrap()).unwrap();
    assert_eq!(changed.terminals[0].arm.as_ref(), Some(&setup.arm));
}

struct Lost {
    setup: Setup,
    pty: Pty,
    _folder: TempDir,
}

impl Drop for Lost {
    fn drop(&mut self) {
        self.pty.kill();
    }
}

fn after_a_crash(field: &str, start_time_off_by: u64) -> Lost {
    let setup = Setup::new("exit 0");
    let folder = tempfile::tempdir().unwrap();
    let program = folder.path().join("cli.sh");
    let script = "#!/bin/sh\ntrap '' HUP TERM\necho $$ > pid\n/bin/sleep 60 &\necho $! > left\nwhile :; do /bin/sleep 0.1; done\n";
    fs::write(&program, script).unwrap();
    fs::set_permissions(&program, Permissions::from_mode(0o755)).unwrap();
    let command = PtyCommand {
        program,
        start_as: StartAs::Program { args: Vec::new() },
        folder: folder.path().to_path_buf(),
        env: BTreeMap::new(),
    };
    let pty = Pty::open(SIZE, &command).unwrap();
    wait_until("the lost CLI", || folder.path().join("left").exists());
    let started = look_up(pty.process()).unwrap().unwrap().started_micros;
    let attached = format!(
        "  attached:\n    {field}:\n      process: {}\n      started: {}\n",
        pty.process(),
        started - start_time_off_by
    );
    let setup = setup.after_takod_stopped(|file| {
        let saved = fs::read_to_string(file).unwrap();
        fs::write(file, with_attached(&saved, &attached)).unwrap();
    });
    Lost {
        setup,
        pty,
        _folder: folder,
    }
}

fn with_attached(saved: &str, attached: &str) -> String {
    let base = saved
        .lines()
        .find(|line| line.starts_with("  base: "))
        .expect("the arm has no base");
    saved.replacen(&format!("{base}\n"), &format!("{base}\n{attached}"), 1)
}

#[test]
fn after_a_crash_takod_ends_a_cli_that_lost_its_terminal_and_unlocks_the_arm() {
    let lost = after_a_crash("terminal_cli", 0);
    assert_eq!(lost.setup.state(), ArmState::Attached);
    wait_until("the end of the lost CLI", || {
        lost.setup.state() != ArmState::Attached
    });
    assert!(!lost.pty.has_processes());
    assert!(!lost.setup.saved().contains("attached:"));
}

#[test]
fn a_cli_in_your_own_terminal_goes_on_after_a_crash() {
    let lost = after_a_crash("cli", 0);
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(lost.setup.state(), ArmState::Attached);
    assert!(!lost.pty.has_exited());
}

#[test]
fn a_process_that_only_has_the_same_id_goes_on() {
    let lost = after_a_crash("terminal_cli", 1);
    assert_ne!(lost.setup.state(), ArmState::Attached);
    std::thread::sleep(Duration::from_millis(500));
    assert!(!lost.pty.has_exited());
}
