pub mod arms;
#[cfg(target_os = "macos")]
pub mod chat_model;
pub mod clock;
pub mod development_build;
#[cfg(debug_assertions)]
pub mod fake_notifier;
pub mod git;
pub mod language_servers;
pub mod lesson_answers;
pub mod lessons;
pub mod loops;
pub mod no_downloads;
pub mod notes;
pub mod one_agent;
pub mod program;
pub mod real_agent;
pub mod remote_mcp;
pub mod runs_directly;
#[cfg(target_os = "macos")]
pub mod signed_apps;
pub mod tako_server;
#[cfg(debug_assertions)]
pub mod terminals;
#[cfg(target_os = "macos")]
pub mod traces;
pub mod your_agent;
pub mod your_programs;

use std::io::{BufRead, BufReader, Write};
use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::no_downloads::NoDownloads;
use serde_json::Value;
use tako_platform::only_holder;
use tako_protocol::socket::SharedSocket;
use tako_protocol::storage::FileVaultState;
use tako_protocol::types::{ClientKind, StopReason};
use tako_protocol::{Client, Notification, Request};
use tako_testkit::{FixedSystemProtection, TempHome};
use takod::{Config, DiskEncryption, ServeError};
use tokio::sync::oneshot;

pub const WAIT: Duration = Duration::from_secs(10);
const NO_CLI: &str = "/no/such/cli";
const POLL: Duration = Duration::from_millis(10);

type Outcome = Result<StopReason, ServeError>;

pub struct TestTakod {
    home: Arc<TempHome>,
    _arm_temp: tempfile::TempDir,
    thread: Option<JoinHandle<Outcome>>,
    shutdown: Option<oneshot::Sender<()>>,
}

impl TestTakod {
    pub fn start() -> TestTakod {
        TestTakod::start_with(|_| {})
    }

    pub fn start_with(change: impl FnOnce(&mut Config)) -> TestTakod {
        TestTakod::start_in(TempHome::new(), change)
    }

    pub fn start_in(home: TempHome, change: impl FnOnce(&mut Config)) -> TestTakod {
        TestTakod::start_shared(Arc::new(home), change)
    }

    pub fn start_shared(home: Arc<TempHome>, change: impl FnOnce(&mut Config)) -> TestTakod {
        let arm_temp = tempfile::tempdir().expect("can't make a temp folder for arms");
        let mut config = Config::new(home.path().to_path_buf());
        config.auto_picks_from = Vec::new();
        config.arm_temp = arm_temp.path().to_path_buf();
        config.disk_encryption = Arc::new(FixedFileVault(FileVaultState::On));
        config.system_protection = Arc::new(FixedSystemProtection::On);
        config.installer = Arc::new(NoDownloads);
        config.gh = PathBuf::from(NO_CLI);
        config.glab = PathBuf::from(NO_CLI);
        change(&mut config);
        let (shutdown, shutdown_received) = oneshot::channel::<()>();
        let thread = thread::spawn(move || {
            takod::run_until(config, async {
                let _ = shutdown_received.await;
            })
        });
        let mut takod = TestTakod {
            home,
            _arm_temp: arm_temp,
            thread: Some(thread),
            shutdown: Some(shutdown),
        };
        takod.wait_until_listening();
        takod
    }

    pub fn home(&self) -> &Path {
        self.home.path()
    }

    pub fn shared_home(&self) -> Arc<TempHome> {
        Arc::clone(&self.home)
    }

    pub fn socket_path(&self) -> std::path::PathBuf {
        self.home.socket_path()
    }

    pub fn connect(&self) -> Client {
        only_holder::connect(&self.socket_path()).expect("can't connect to takod")
    }

    pub fn connect_as(&self, kind: ClientKind) -> Client {
        let client = self.connect();
        client.hello(kind).expect("takod.hello failed");
        client
    }

    pub fn connect_raw(&self) -> RawConnection {
        let stream = SharedSocket::connect(&self.socket_path()).expect("can't connect to takod");
        stream.set_read_timeout(Some(WAIT)).unwrap();
        RawConnection {
            reader: BufReader::new(stream.clone()),
            writer: stream,
        }
    }

    pub fn wait_for_exit(mut self) -> Outcome {
        let thread = self.thread.take().expect("takod already stopped");
        join_within(thread, WAIT)
    }

    fn wait_until_listening(&mut self) {
        let started = Instant::now();
        while Client::connect(&self.socket_path()).is_err() {
            if self.thread.as_ref().is_some_and(JoinHandle::is_finished) {
                let outcome = self.thread.take().unwrap().join().unwrap();
                panic!("takod stopped at start: {outcome:?}");
            }
            assert!(started.elapsed() < WAIT, "takod didn't listen in time");
            thread::sleep(POLL);
        }
    }
}

impl Drop for TestTakod {
    fn drop(&mut self) {
        let Some(thread) = self.thread.take() else {
            return;
        };
        if let Some(shutdown) = self.shutdown.take() {
            let _ = shutdown.send(());
        }
        let _ = join_within(thread, WAIT);
    }
}

fn join_within(thread: JoinHandle<Outcome>, limit: Duration) -> Outcome {
    let started = Instant::now();
    while !thread.is_finished() {
        assert!(started.elapsed() < limit, "takod didn't stop in time");
        thread::sleep(POLL);
    }
    thread.join().expect("takod panicked")
}

pub trait Connect {
    fn connect_as(&self, kind: ClientKind) -> Client;
}

impl Connect for TestTakod {
    fn connect_as(&self, kind: ClientKind) -> Client {
        TestTakod::connect_as(self, kind)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct FixedFileVault(pub FileVaultState);

impl DiskEncryption for FixedFileVault {
    fn filevault(&self) -> FileVaultState {
        self.0
    }
}

pub struct RawConnection {
    reader: BufReader<SharedSocket>,
    writer: SharedSocket,
}

impl RawConnection {
    pub fn send_line(&mut self, line: &[u8]) {
        let mut framed = line.to_vec();
        framed.push(b'\n');
        let _ = self.writer.write_all(&framed);
    }

    pub fn share(&self) -> OwnedFd {
        self.writer
            .try_clone()
            .expect("can't copy the socket")
            .into()
    }

    pub fn read_json(&mut self) -> Option<Value> {
        let mut line = String::new();
        match self.reader.read_line(&mut line) {
            Ok(0) | Err(_) => None,
            Ok(_) => Some(serde_json::from_str(&line).expect("takod sent bad JSON")),
        }
    }
}

pub fn next_notification_named(client: &Client, method: &str) -> Notification {
    let started = Instant::now();
    loop {
        let left = WAIT.saturating_sub(started.elapsed());
        let notification = client
            .notifications()
            .recv_timeout(left)
            .unwrap_or_else(|error| panic!("no {method} notification in time: {error}"));
        if notification.method == method {
            return notification;
        }
    }
}

pub fn next_request(client: &Client) -> Request {
    receive(&client.requests(), "request from takod")
}

fn receive<T>(receiver: &Receiver<T>, what: &str) -> T {
    receiver
        .recv_timeout(WAIT)
        .unwrap_or_else(|error| panic!("no {what} in time: {error}"))
}
