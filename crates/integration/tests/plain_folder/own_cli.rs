use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};

use tako_integration::arms::{Arms, rpc_error};
use tako_integration::one_agent::{LOADS, NEW, TURN, listed_arm};
use tako_integration::terminals::SIZE;
use tako_protocol::arm::{ArmId, ArmTurnEnded};
use tako_protocol::attach::ArmBusyData;
use tako_protocol::folder::PutBack;
use tako_protocol::session::ArmState;
use tako_protocol::terminal::{Terminal, TerminalOpenParams, TerminalStart};
use tako_protocol::types::ClientKind;
use tako_protocol::{CallError, Client, RpcError, code, method};

use super::undo::{asked, undo};
use super::{
    Course, FAKE_AGENT, LONG_TURN, MB, WRITES, hears_reading, open_another_session, set_mode,
    start_and_end_the_turn, wait_until, waits_for,
};

const WRITES_UNTIL_THE_END: &str =
    "echo cli > cli.txt; while [ ! -e \"${0%/*}/end\" ]; do /bin/sleep 0.05; done";
const READS_SETTINGS: &str =
    "untrusted: { meta: { fake.trustWorkspace: false } }\nrepo_config: [settings.json]\n";
const NO_PROGRAM: &str = "exit 0";
const WAITS_AND_CLOSES: &str = "    - expect: session/close\n";

struct Setup {
    course: Course,
    arms: Arms,
    arm: ArmId,
    program: tempfile::TempDir,
}

impl Setup {
    fn new(turn: &str) -> Setup {
        Setup::with_cli(turn, NO_PROGRAM)
    }

    fn with_cli(turn: &str, cli: &str) -> Setup {
        Setup::with_agent(Path::new(FAKE_AGENT), turn, cli)
    }

    fn with_agent(agent: &Path, turn: &str, cli: &str) -> Setup {
        let program = tempfile::tempdir().unwrap();
        let path = program.path().join("agent-cli.sh");
        fs::write(&path, format!("#!/bin/sh\n{cli}\n")).unwrap();
        set_mode(&path, 0o755);
        let course = Course::with_agent(
            agent,
            &format!("{LOADS}{NEW}{turn}{WAITS_AND_CLOSES}"),
            &format!("attach: {} {{session}}\n{READS_SETTINGS}", path.display()),
        );
        let arms = course.open_as_the_app();
        let arm = start_and_end_the_turn(&arms);
        Setup {
            course,
            arms,
            arm,
            program,
        }
    }

    fn after_takod_stopped(self, meanwhile: impl FnOnce()) -> Setup {
        drop(self.arms);
        meanwhile();
        Setup {
            arms: self.course.open_as_the_app(),
            ..self
        }
    }

    fn folder(&self) -> &Path {
        self.course.folder.path()
    }

    fn path(&self, name: &str) -> PathBuf {
        self.folder().join(name)
    }

    fn write(&self, name: &str) {
        fs::write(self.path(name), name).unwrap();
    }

    fn attach(&self) -> Client {
        let cli = self.arms.takod.connect_as(ClientKind::Cli);
        cli.attach_arm(&self.arm).unwrap();
        cli
    }

    fn attach_with_a_process(&self) -> (Client, Child) {
        let cli = self.attach();
        let process = Command::new("/bin/sleep").arg("60").spawn().unwrap();
        cli.arm_cli_started(&self.arm, process.id()).unwrap();
        (cli, process)
    }

    fn try_to_open(&self) -> Result<Terminal, CallError> {
        self.arms.app.open_terminal(&TerminalOpenParams {
            session: self.arms.session.clone(),
            size: SIZE,
            start: TerminalStart::Arm {
                arm: self.arm.clone(),
            },
        })
    }

    fn state(&self) -> ArmState {
        listed_arm(&self.arms, &self.arm).state
    }

    fn wait_until_it_closed(&self) {
        wait_until("a closed CLI", || {
            (self.state() == ArmState::Stopped).then_some(())
        });
    }

    fn start_another(&self, turn: &str) -> ArmId {
        self.course
            .agent
            .write_script(&format!("{LOADS}{NEW}{turn}"));
        self.arms.start("fake", "Explain leaves")
    }

    fn undo_all(&self) -> Result<PutBack, CallError> {
        self.arms
            .app
            .undo_in_folder(&undo(self.folder(), &self.arms))
    }

    fn undone(&self) -> Vec<String> {
        self.undo_all().unwrap().files
    }
}

fn busy_arm(refused: &RpcError) -> (ArmId, bool) {
    assert_eq!(refused.code, code::ARM_BUSY);
    let busy: ArmBusyData = refused.data_as().unwrap();
    (busy.arm, busy.attached)
}

fn end(mut process: Child) {
    process.kill().unwrap();
    process.wait().unwrap();
}

#[test]
fn a_cli_never_opens_with_settings_that_just_changed() {
    let setup = Setup::new(WRITES);
    setup.write("settings.json");
    let cli = setup.arms.takod.connect_as(ClientKind::Cli);
    let refused = rpc_error(cli.attach_arm(&setup.arm));
    assert_eq!(refused.code, code::NOT_TRUSTED);
}

#[test]
fn a_cli_is_one_turn_and_your_edits_from_before_it_stay_yours() {
    let setup = Setup::new(WRITES);
    setup.write("week-1.txt");
    let cli = setup.attach();
    setup.write("cli.txt");
    cli.detach_arm(&setup.arm).unwrap();
    assert_eq!(setup.state(), ArmState::Stopped);
    let question = asked(setup.undo_all());
    assert_eq!(question.files, ["week-1.txt"]);
    assert_eq!(question.after, Some(setup.arm.clone()));
    setup.write("cli.txt.yours");
    let question = asked(setup.undo_all());
    assert_eq!(question.files, ["cli.txt.yours", "week-1.txt"]);
}

#[test]
fn the_first_change_of_an_arm_can_come_from_its_cli() {
    let setup = Setup::new(TURN);
    let cli = setup.attach();
    setup.write("cli.txt");
    cli.detach_arm(&setup.arm).unwrap();
    assert_eq!(setup.undone(), ["cli.txt"]);
    assert!(!setup.path("cli.txt").exists());
}

#[test]
fn another_arm_waits_until_the_cli_closes() {
    let setup = Setup::new(TURN);
    let cli = setup.attach();
    let second = setup.start_another(TURN);
    assert_eq!(waits_for(&setup.arms, &second), Some(setup.arm.clone()));
    assert_eq!(setup.course.agent.prompts_sent(), ["Explain trees"]);
    cli.detach_arm(&setup.arm).unwrap();
    assert_eq!(waits_for(&setup.arms, &second), None);
    let _: ArmTurnEnded = setup.arms.next_of(method::ARM_TURN_ENDED, &second);
}

#[test]
fn an_arm_in_another_session_waits_too() {
    let setup = Setup::new(TURN);
    let cli = setup.attach();
    let mut other = setup.arms.params(None, "fake", "Explain leaves");
    other.session = open_another_session(&setup.arms, setup.folder());
    let second = setup.arms.app.start_arm(&other).unwrap().arm;
    assert_eq!(waits_for(&setup.arms, &second), Some(setup.arm.clone()));
    cli.detach_arm(&setup.arm).unwrap();
    assert_eq!(waits_for(&setup.arms, &second), None);
}

#[test]
fn a_cli_never_waits_for_an_arm_that_writes() {
    let setup = Setup::new(TURN);
    let second = setup.start_another(LONG_TURN);
    hears_reading(&setup.arms, &second);
    let cli = setup.arms.takod.connect_as(ClientKind::Cli);
    let refused = rpc_error(cli.attach_arm(&setup.arm));
    assert_eq!(busy_arm(&refused), (second.clone(), false));
    let refused = rpc_error(setup.try_to_open());
    assert_eq!(busy_arm(&refused), (second.clone(), false));
    assert_eq!(setup.state(), ArmState::Running);
    setup.arms.app.cancel_arm(&second).unwrap();
    let _: ArmTurnEnded = setup.arms.next_of(method::ARM_TURN_ENDED, &second);
    cli.attach_arm(&setup.arm).unwrap();
    let third = setup.arms.start("fake", "Explain leaves");
    assert_eq!(waits_for(&setup.arms, &third), Some(setup.arm.clone()));
}

#[test]
fn a_second_cli_in_the_folder_is_refused_with_the_arm_that_is_open() {
    let setup = Setup::new(TURN);
    let second = start_and_end_the_turn(&setup.arms);
    let _cli = setup.attach();
    let other = setup.arms.takod.connect_as(ClientKind::Cli);
    let refused = rpc_error(other.attach_arm(&second));
    assert_eq!(busy_arm(&refused), (setup.arm.clone(), true));
}

#[test]
fn a_restart_keeps_the_folder_locked_while_the_cli_runs() {
    let setup = Setup::new(TURN);
    let (cli, process) = setup.attach_with_a_process();
    setup.write("cli.txt");
    drop(cli);
    let setup = setup.after_takod_stopped(|| {});
    assert_eq!(setup.state(), ArmState::Attached);
    let refused = rpc_error(setup.undo_all());
    assert_eq!(busy_arm(&refused), (setup.arm.clone(), true));
    let second = setup.start_another(TURN);
    assert_eq!(waits_for(&setup.arms, &second), Some(setup.arm.clone()));
    setup.write("cli-2.txt");
    end(process);
    assert_eq!(waits_for(&setup.arms, &second), None);
    let _: ArmTurnEnded = setup.arms.next_of(method::ARM_TURN_ENDED, &second);
    assert_eq!(setup.state(), ArmState::Stopped);
    assert_eq!(setup.undone(), ["cli-2.txt", "cli.txt"]);
}

#[test]
fn what_a_cli_wrote_while_takod_was_down_is_the_arms() {
    let setup = Setup::new(WRITES);
    setup.write("week-1.txt");
    let (cli, process) = setup.attach_with_a_process();
    drop(cli);
    let written = setup.path("cli.txt");
    let setup = setup.after_takod_stopped(|| {
        fs::write(written, "cli").unwrap();
        end(process);
    });
    setup.wait_until_it_closed();
    assert!(!setup.course.agent.saved(&setup.arms).contains("before_cli"));
    assert_eq!(asked(setup.undo_all()).files, ["week-1.txt"]);
}

#[test]
fn a_failed_save_doesnt_open_the_cli() {
    let setup = Setup::new(TURN);
    let store = setup.course.wait_for_the_first_copy(&setup.arms);
    setup.write("yours.txt");
    set_mode(&store.join("objects"), 0o555);
    let cli = setup.arms.takod.connect_as(ClientKind::Cli);
    let refused = rpc_error(cli.attach_arm(&setup.arm));
    set_mode(&store.join("objects"), 0o755);
    assert_eq!(refused.code, code::CANT_SAVE_A_COPY);
    assert!(refused.message.starts_with("tako couldn't save a copy of "));
    assert_eq!(setup.state(), ArmState::Running);
    let second = setup.start_another(TURN);
    let _: ArmTurnEnded = setup.arms.next_of(method::ARM_TURN_ENDED, &second);
    cli.attach_arm(&setup.arm).unwrap();
}

#[test]
fn a_terminal_with_the_arm_is_one_turn_too() {
    let setup = Setup::with_cli(TURN, WRITES_UNTIL_THE_END);
    setup.try_to_open().unwrap();
    wait_until("the CLI's file", || {
        setup.path("cli.txt").exists().then_some(())
    });
    let second = setup.start_another(TURN);
    assert_eq!(waits_for(&setup.arms, &second), Some(setup.arm.clone()));
    fs::write(setup.program.path().join("end"), "").unwrap();
    assert_eq!(waits_for(&setup.arms, &second), None);
    let _: ArmTurnEnded = setup.arms.next_of(method::ARM_TURN_ENDED, &second);
    setup.wait_until_it_closed();
    assert_eq!(setup.undone(), ["cli.txt"]);
}

#[test]
fn what_an_arm_wrote_in_a_terminal_that_you_close_is_the_arms() {
    let setup = Setup::with_cli(TURN, WRITES_UNTIL_THE_END);
    let terminal = setup.try_to_open().unwrap();
    wait_until("the CLI's file", || {
        setup.path("cli.txt").exists().then_some(())
    });
    setup.arms.app.close_terminal(&terminal.terminal).unwrap();
    setup.wait_until_it_closed();
    assert_eq!(setup.undone(), ["cli.txt"]);
}

#[test]
fn a_stop_of_takod_saves_what_a_terminal_wrote() {
    let setup = Setup::with_cli(TURN, WRITES_UNTIL_THE_END);
    setup.try_to_open().unwrap();
    wait_until("the CLI's file", || {
        setup.path("cli.txt").exists().then_some(())
    });
    let setup = setup.after_takod_stopped(|| {});
    setup.wait_until_it_closed();
    assert_eq!(setup.undone(), ["cli.txt"]);
}

#[test]
fn a_cli_that_doesnt_start_after_the_save_leaves_the_folder_free() {
    let wrapper = tempfile::tempdir().unwrap();
    let to_remove = wrapper.path().join("to-remove");
    let agent = wrapper.path().join("agent.sh");
    let script = format!(
        "#!/bin/sh\n'{FAKE_AGENT}' \"$@\"\n[ ! -e {list} ] || /bin/rm -f \"$(/bin/cat {list})\"\n",
        list = to_remove.display(),
    );
    fs::write(&agent, script).unwrap();
    set_mode(&agent, 0o755);
    let setup = Setup::with_agent(&agent, TURN, NO_PROGRAM);
    let program = setup.program.path().join("agent-cli.sh");
    fs::write(&to_remove, program.to_str().unwrap()).unwrap();
    let refused = rpc_error(setup.try_to_open());
    assert_eq!(refused.code, code::CANT_START_SHELL);
    assert_eq!(setup.state(), ArmState::Stopped);
    let saved = setup.course.agent.saved(&setup.arms);
    assert!(!saved.contains("before_cli"), "{saved}");
    let second = setup.start_another(TURN);
    let _: ArmTurnEnded = setup.arms.next_of(method::ARM_TURN_ENDED, &second);
}

#[test]
fn a_folder_that_holds_too_much_opens_with_the_lock_and_no_copy() {
    let setup = Setup::new(TURN);
    for name in 0..103 {
        let path = setup.path(&format!("{name}.bin"));
        fs::File::create(path).unwrap().set_len(10 * MB).unwrap();
    }
    let cli = setup.attach();
    assert_eq!(setup.state(), ArmState::Attached);
    assert!(!setup.course.agent.saved(&setup.arms).contains("before_cli"));
    let other = setup.arms.takod.connect_as(ClientKind::Cli);
    let refused = rpc_error(setup.undo_all());
    assert_eq!(busy_arm(&refused), (setup.arm.clone(), true));
    cli.detach_arm(&setup.arm).unwrap();
    assert_eq!(setup.state(), ArmState::Stopped);
    other.attach_arm(&setup.arm).unwrap();
}
