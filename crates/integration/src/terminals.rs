mod attached;

use std::fs::{self, Permissions};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use tako_platform::account::Account;
use tako_protocol::terminal::{GridSize, Terminal, TerminalOpenParams, TerminalStart};
use tako_protocol::types::{ClientKind, SessionId};
use tako_protocol::{CallError, Client};
use takod::app_check::AppRule;

use crate::{TestTakod, WAIT};

pub use attached::Attached;

const POLL: Duration = Duration::from_millis(10);

pub const SIZE: GridSize = GridSize {
    columns: 80,
    rows: 24,
    cell_width: 8,
    cell_height: 16,
};

pub struct TerminalSetup {
    pub takod: TestTakod,
    pub app: Client,
    pub session: SessionId,
    pub folder: PathBuf,
    folders: tempfile::TempDir,
}

impl TerminalSetup {
    pub fn with_shell(script: &str) -> TerminalSetup {
        let folders = tempfile::tempdir().expect("can't make a temp folder");
        let home = new_folder(folders.path(), "home");
        let folder = new_folder(folders.path(), "api");
        let shell = write_script(folders.path(), script);
        let this_program = std::env::current_exe().expect("this test has no path");
        let takod = TestTakod::start_with(|config| {
            config.app_rule = AppRule::Program(this_program);
            config.account = Some(Account {
                name: "example".to_string(),
                home,
                shell,
                temp_folder: None,
                ssh_agent: None,
                locale: "en_US.UTF-8".to_string(),
            });
        });
        let app = takod.connect_as(ClientKind::App);
        let session = app
            .open_session(vec![folder.clone()])
            .expect("can't open a session")
            .session;
        TerminalSetup {
            takod,
            app,
            session,
            folder,
            folders,
        }
    }

    pub fn try_to_open(&self, session: &SessionId, folder: &Path) -> Result<Terminal, CallError> {
        self.app.open_terminal(&TerminalOpenParams {
            session: session.clone(),
            size: SIZE,
            start: TerminalStart::Shell {
                folder: folder.to_path_buf(),
            },
        })
    }

    pub fn open(&self) -> Terminal {
        self.try_to_open(&self.session, &self.folder)
            .expect("can't open a terminal")
    }

    pub fn new_app(&self) -> Client {
        self.takod.connect_as(ClientKind::App)
    }

    pub fn attach(&self, terminal: &Terminal) -> Attached {
        self.attach_with(terminal, SIZE)
    }

    pub fn attach_with(&self, terminal: &Terminal, size: GridSize) -> Attached {
        let channel = self
            .new_app()
            .attach_terminal(&terminal.terminal, size)
            .expect("can't attach to the terminal");
        Attached::restore(channel)
    }

    pub fn terminals(&self) -> Vec<Terminal> {
        self.app
            .list_terminals(&self.session)
            .expect("can't list the terminals")
            .terminals
    }

    pub fn new_folder(&self, name: &str) -> PathBuf {
        new_folder(self.folders.path(), name)
    }

    pub fn file(&self, name: &str) -> PathBuf {
        self.folder.join(name)
    }

    pub fn wait_for_line(&self, name: &str) -> String {
        let path = self.file(name);
        wait_until(name, || {
            fs::read_to_string(&path).is_ok_and(|text| text.ends_with('\n'))
        });
        fs::read_to_string(&path).unwrap().trim().to_string()
    }
}

pub fn wait_until(what: &str, is_done: impl Fn() -> bool) {
    let started = Instant::now();
    while !is_done() {
        assert!(started.elapsed() < WAIT, "{what} didn't happen in time");
        thread::sleep(POLL);
    }
}

#[cfg(target_os = "macos")]
pub fn footprint() -> u64 {
    let process = std::process::id() as libc::c_int;
    let mut usage: libc::rusage_info_v2 = unsafe { std::mem::zeroed() };
    let code =
        unsafe { libc::proc_pid_rusage(process, libc::RUSAGE_INFO_V2, (&raw mut usage).cast()) };
    assert_eq!(code, 0, "can't read the memory use");
    usage.ri_phys_footprint
}

fn new_folder(parent: &Path, name: &str) -> PathBuf {
    let folder = parent.join(name);
    fs::create_dir(&folder).expect("can't make a folder");
    fs::canonicalize(folder).expect("the folder is gone")
}

fn write_script(folder: &Path, script: &str) -> PathBuf {
    let path = folder.join("test-shell");
    fs::write(&path, format!("#!/bin/sh\n{script}\n")).expect("can't write the shell");
    fs::set_permissions(&path, Permissions::from_mode(0o700)).expect("can't change the shell");
    path
}
