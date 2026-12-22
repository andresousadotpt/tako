use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use tako_integration::WAIT;
use tako_integration::arms::{Arms, rpc_error};
use tako_integration::one_agent::{LOADS, NEW, OneAgent, TURN, listed_arm};
use tako_platform::running::look_up;
use tako_protocol::arm::{ArmId, ArmTurnEnded};
use tako_protocol::attach::ArmInCliData;
use tako_protocol::session::ArmState;
use tako_protocol::types::ClientKind;
use tako_protocol::{RpcError, code, method};
use tempfile::TempDir;

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");
const ATTACH_ARM: &str = env!("CARGO_BIN_EXE_attach-arm");
const POLL: Duration = Duration::from_millis(20);

struct AgentCli {
    folder: TempDir,
}

impl AgentCli {
    fn new() -> AgentCli {
        let cli = AgentCli {
            folder: tempfile::tempdir().unwrap(),
        };
        let script = format!(
            "#!/bin/sh\necho $$ > '{pid}.new' && /bin/mv '{pid}.new' '{pid}'\ncount=0\nwhile [ ! -e '{end}' ] && [ $count -lt 600 ]; do /bin/sleep 0.05; count=$((count + 1)); done\n",
            pid = cli.pid_file().display(),
            end = cli.end_file().display(),
        );
        fs::write(cli.program(), script).unwrap();
        fs::set_permissions(cli.program(), fs::Permissions::from_mode(0o755)).unwrap();
        cli
    }

    fn program(&self) -> PathBuf {
        self.folder.path().join("agent-cli.sh")
    }

    fn pid_file(&self) -> PathBuf {
        self.folder.path().join("pid")
    }

    fn end_file(&self) -> PathBuf {
        self.folder.path().join("end")
    }

    fn process(&self) -> u32 {
        wait_until(|| self.pid_file().exists());
        let text = fs::read_to_string(self.pid_file()).unwrap();
        text.trim().parse().unwrap()
    }

    fn end(&self) {
        fs::write(self.end_file(), "").unwrap();
    }
}

impl Drop for AgentCli {
    fn drop(&mut self) {
        self.end();
    }
}

struct Attached {
    agent: OneAgent,
    arms: Arms,
    arm: ArmId,
    tako: Child,
    cli: AgentCli,
}

fn wait_until(is_true: impl Fn() -> bool) {
    let started = Instant::now();
    while !is_true() {
        assert!(started.elapsed() < WAIT, "it didn't happen in time");
        thread::sleep(POLL);
    }
}

fn state(arms: &Arms, arm: &ArmId) -> ArmState {
    listed_arm(arms, arm).state
}

fn ended_turn(cli: &AgentCli) -> (OneAgent, Arms, ArmId) {
    let agent = OneAgent::with_profile(
        Path::new(FAKE_AGENT),
        &format!("{LOADS}{NEW}{TURN}"),
        &format!("attach: {} {{session}}\n", cli.program().display()),
    );
    let arms = agent.open();
    let arm = arms.start("fake", "Fix the bug");
    let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    (agent, arms, arm)
}

fn attached() -> Attached {
    let cli = AgentCli::new();
    let (agent, arms, arm) = ended_turn(&cli);
    let tako = Command::new(ATTACH_ARM)
        .arg(agent.home.path())
        .arg(&arms.session.0)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    cli.process();
    wait_until(|| agent.saved(&arms).contains("cli:"));
    Attached {
        agent,
        arms,
        arm,
        tako,
        cli,
    }
}

fn process_in(refused: &RpcError) -> Option<u32> {
    assert_eq!(refused.code, code::ARM_BUSY);
    let data: ArmInCliData = refused.data_as().unwrap();
    assert!(data.busy.attached);
    data.process
}

fn restarted(agent: &OneAgent, arms: Arms) -> Arms {
    drop(arms);
    agent.open()
}

fn assert_ended_well(output: &Output) {
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{errors}");
    assert_eq!(errors, "");
}

#[test]
fn an_arm_stays_locked_while_its_cli_runs_even_when_tako_ends() {
    let mut attached = attached();
    let cli = attached.cli.process();
    attached.tako.kill().unwrap();
    attached.tako.wait().unwrap();
    thread::sleep(Duration::from_millis(1500));
    let (arms, arm) = (&attached.arms, &attached.arm);
    assert_eq!(state(arms, arm), ArmState::Attached);
    let refused = rpc_error(arms.app.prompt_arm(arm, "Hi"));
    assert_eq!(process_in(&refused), Some(cli));
    assert_eq!(
        refused.message,
        format!(
            "{arm} is open in its agent's CLI (process {cli}). Exit the CLI, or end that process, to use the arm in tako."
        )
    );
    attached.cli.end();
    wait_until(|| state(arms, arm) == ArmState::Stopped);
    assert!(!attached.agent.saved(arms).contains("attached:"));
}

#[test]
fn a_restart_of_takod_keeps_the_arm_locked_until_its_cli_ends() {
    let attached = attached();
    let cli = attached.cli.process();
    let arms = restarted(&attached.agent, attached.arms);
    assert_eq!(state(&arms, &attached.arm), ArmState::Attached);
    let refused = rpc_error(arms.app.prompt_arm(&attached.arm, "Hi"));
    assert_eq!(process_in(&refused), Some(cli));
    assert!(look_up(cli).unwrap().is_some());
    attached.cli.end();
    assert_ended_well(&attached.tako.wait_with_output().unwrap());
    wait_until(|| state(&arms, &attached.arm) == ArmState::Stopped);
}

#[test]
fn a_cli_that_ends_while_takod_is_stopped_leaves_no_lock() {
    let attached = attached();
    let session = attached.arms.session.clone();
    drop(attached.arms);
    attached.cli.end();
    assert_ended_well(&attached.tako.wait_with_output().unwrap());
    let arms = attached.agent.open();
    assert_eq!(arms.session, session);
    assert_eq!(state(&arms, &attached.arm), ArmState::Stopped);
}

#[test]
fn a_process_id_that_was_used_again_doesnt_lock_the_arm() {
    let cli = AgentCli::new();
    let (agent, arms, arm) = ended_turn(&cli);
    let caller = arms.takod.connect_as(ClientKind::Cli);
    caller.attach_arm(&arm).unwrap();
    let file = agent.session_file(&arms);
    let own = std::process::id();
    let started = look_up(own).unwrap().unwrap().started_micros;
    let arms = restarted(&agent, arms);
    assert_eq!(state(&arms, &arm), ArmState::Attached);
    drop(arms);
    let saved = fs::read_to_string(&file).unwrap();
    assert!(saved.contains(&format!("process: {own}")), "{saved}");
    let changed = saved.replace(&started.to_string(), &(started - 1).to_string());
    assert_ne!(changed, saved);
    fs::write(&file, changed).unwrap();
    assert_eq!(state(&agent.open(), &arm), ArmState::Stopped);
}

#[test]
fn takod_takes_only_a_child_of_the_tako_that_attached() {
    let cli = AgentCli::new();
    let (_agent, arms, arm) = ended_turn(&cli);
    let mut child = Command::new("/bin/sleep").arg("30").spawn().unwrap();
    let holder = arms.takod.connect_as(ClientKind::Cli);
    let other = arms.takod.connect_as(ClientKind::Cli);
    let refused = |result| assert_eq!(rpc_error(result).code, code::INVALID_REQUEST);
    refused(holder.arm_cli_started(&arm, child.id()));
    holder.attach_arm(&arm).unwrap();
    refused(other.arm_cli_started(&arm, child.id()));
    refused(holder.arm_cli_started(&arm, std::process::id()));
    refused(holder.arm_cli_started(&arm, 1));
    holder.arm_cli_started(&arm, child.id()).unwrap();
    refused(holder.arm_cli_started(&arm, child.id()));
    let still_runs = rpc_error(holder.detach_arm(&arm));
    assert_eq!(process_in(&still_runs), Some(child.id()));
    child.kill().unwrap();
    child.wait().unwrap();
    holder.detach_arm(&arm).unwrap();
    assert_eq!(state(&arms, &arm), ArmState::Stopped);
}
