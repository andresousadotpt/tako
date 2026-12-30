use std::ffi::OsString;
use std::fs;
use std::path::Path;
use std::process::Command as Process;
use std::time::Duration;

use tako_platform::running::look_up;
use tako_platform::sandbox::{Command, Confined, Sandbox, Seatbelt};
use tempfile::TempDir;

use super::program::{How, run};
use super::room::{Room, clear, left_by_a_stopped_takod};
use super::{Stop, TestFolders, test_command, test_policy};

const LIMIT: Duration = Duration::from_secs(60);
const DETACHES_TWICE: &str = r#"/usr/bin/perl -e 'use POSIX; exit if fork; POSIX::setsid(); exit if fork; POSIX::setsid(); $SIG{TERM} = "IGNORE"; open(F, ">left.new"); print F $$; close F; rename("left.new", "left"); chdir "/"; close STDOUT; close STDERR; sleep 60'"#;
const WAITS_FOR_IT: &str = "while [ ! -s left ]; do sleep 0.02; done";

struct FakeMac {
    _root: TempDir,
    folders: TestFolders,
}

impl FakeMac {
    fn new() -> FakeMac {
        let root = tempfile::tempdir_in("/private/tmp").unwrap();
        let home = root.path().canonicalize().unwrap();
        let tako_home = home.join(".tako");
        fs::create_dir(&tako_home).unwrap();
        let folders = TestFolders {
            own: Room::free_folder(&tako_home).unwrap(),
            repo_folders: Vec::new(),
            home,
            tako_home,
        };
        Room::new(&folders).unwrap();
        FakeMac {
            _root: root,
            folders,
        }
    }

    fn sandboxed(&self, line: &str) -> Command {
        let command = test_command(line, &OsString::from("/usr/bin:/bin"), &self.folders);
        let policy = test_policy(&self.folders);
        Seatbelt::default().wrap(command, &policy).unwrap()
    }

    fn confined(&self) -> Confined {
        Confined::to(&self.folders.copy(), &self.folders.own).unwrap()
    }

    fn left(&self) -> u32 {
        process_in(&self.folders.copy().join("left"))
    }
}

fn process_in(file: &Path) -> u32 {
    fs::read_to_string(file).unwrap().trim().parse().unwrap()
}

fn is_running(process: u32) -> bool {
    look_up(process).unwrap().is_some()
}

fn start(mac: &FakeMac, line: &str) {
    let command = mac.sandboxed(line);
    let status = Process::new(&command.program)
        .args(&command.args)
        .env_clear()
        .envs(command.env.clone())
        .current_dir(mac.folders.copy())
        .status();
    assert!(status.unwrap().success());
}

#[tokio::test]
#[ignore = "needs sandbox-exec on a real Mac, outside any other sandbox"]
async fn a_process_that_detached_twice_ends_with_its_test() {
    let mac = FakeMac::new();
    let command = mac.sandboxed(&format!("{DETACHES_TWICE}; {WAITS_FOR_IT}; echo ok"));
    let (copy, confined) = (mac.folders.copy(), mac.confined());
    let mut stop = Stop::never();
    let ran = run(&command, &copy, &confined, LIMIT, &mut stop, |_, _| {}).await;
    let ran = ran.unwrap();
    assert_eq!(ran.how, How::Passed);
    assert!(ran.is_gone);
    assert!(!is_running(mac.left()));
}

#[tokio::test]
#[ignore = "needs sandbox-exec on a real Mac, outside any other sandbox"]
async fn a_restart_ends_a_process_that_detached_before_a_crash() {
    let mac = FakeMac::new();
    start(&mac, &format!("{DETACHES_TWICE}; {WAITS_FOR_IT}"));
    let left = mac.left();
    assert!(is_running(left));
    clear(left_by_a_stopped_takod(&mac.folders.tako_home)).await;
    assert!(!is_running(left));
    assert!(!mac.folders.own.exists());
}

#[test]
#[ignore = "needs sandbox-exec on a real Mac, outside any other sandbox"]
fn only_the_processes_of_this_test_are_found() {
    let (mac, other) = (FakeMac::new(), FakeMac::new());
    let line = format!("{DETACHES_TWICE}; {WAITS_FOR_IT}");
    start(&mac, &line);
    start(&other, &line);
    let found = |mac: &FakeMac| mac.confined().every_process();
    assert_eq!(found(&mac), [mac.left().cast_signed()]);
    assert_eq!(found(&other), [other.left().cast_signed()]);
    for process in [mac.left(), other.left()] {
        unsafe { libc::kill(process.cast_signed(), libc::SIGKILL) };
    }
}
