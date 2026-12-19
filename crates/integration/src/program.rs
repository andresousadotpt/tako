use std::fs;
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use tako_protocol::Client;
use tako_protocol::home::HOME_VARIABLE;
use tako_protocol::types::ClientKind;
use tako_testkit::TempHome;

use crate::{Connect, WAIT};

const POLL: Duration = Duration::from_millis(10);

pub struct TakodProgram {
    home: TempHome,
    child: Child,
}

impl TakodProgram {
    pub fn start(program: &Path, home: TempHome) -> TakodProgram {
        assert!(
            program.is_file(),
            "{} is missing. Run `make test-e2e`, which builds it first.",
            program.display()
        );
        let child = Command::new(program)
            .env(HOME_VARIABLE, home.path())
            .env("HOME", home.path())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .spawn()
            .expect("can't start takod");
        let mut takod = TakodProgram { home, child };
        takod.wait_until_listening();
        takod
    }

    pub fn wait_for_exit(mut self) -> ExitStatus {
        let started = Instant::now();
        loop {
            if let Some(status) = self.child.try_wait().expect("can't wait for takod") {
                return status;
            }
            assert!(started.elapsed() < WAIT, "takod didn't stop in time");
            thread::sleep(POLL);
        }
    }

    fn wait_until_listening(&mut self) {
        let started = Instant::now();
        while Client::connect(&self.home.socket_path()).is_err() {
            if let Some(status) = self.child.try_wait().expect("can't wait for takod") {
                panic!("takod stopped at start: {status}. Its log:\n{}", self.log());
            }
            assert!(started.elapsed() < WAIT, "takod didn't listen in time");
            thread::sleep(POLL);
        }
    }

    fn log(&self) -> String {
        let folder = self.home.path().join(tako_trace::LOGS_IN_TAKO_HOME);
        let Ok(entries) = fs::read_dir(folder) else {
            return String::new();
        };
        entries
            .flatten()
            .filter_map(|entry| fs::read_to_string(entry.path()).ok())
            .collect()
    }
}

impl Connect for TakodProgram {
    fn connect_as(&self, kind: ClientKind) -> Client {
        let client = Client::connect(&self.home.socket_path()).expect("can't connect to takod");
        client.hello(kind).expect("takod.hello failed");
        client
    }
}

impl Drop for TakodProgram {
    fn drop(&mut self) {
        if matches!(self.child.try_wait(), Ok(None)) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}
