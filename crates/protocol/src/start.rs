use std::fmt;
use std::fs::{File, TryLockError};
use std::io::{self, ErrorKind};
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use crate::client::Client;
use crate::home;

pub const RETRY_EVERY: Duration = Duration::from_millis(50);
pub const START_LIMIT: Duration = Duration::from_secs(3);
pub const QUIT_LIMIT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LaunchError {
    NotRegistered,
    Failed(String),
}

impl fmt::Display for LaunchError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LaunchError::NotRegistered => formatter.write_str("launchd has no takod service"),
            LaunchError::Failed(reason) => formatter.write_str(reason),
        }
    }
}

impl std::error::Error for LaunchError {}

pub trait Launcher {
    fn start_takod(&self) -> Result<(), LaunchError>;
    fn open_app(&self) -> Result<(), LaunchError>;
}

#[derive(Debug)]
pub enum StartError {
    Connect(io::Error),
    Launch(LaunchError),
    NoApp(LaunchError),
    TimedOut(Duration),
}

impl fmt::Display for StartError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StartError::Connect(error) => write!(formatter, "Can't connect to takod: {error}."),
            StartError::Launch(error) => write!(formatter, "Can't start takod: {error}."),
            StartError::NoApp(error) => write!(
                formatter,
                "takod isn't set up, and tako can't open the app to set it up: {error}. Install tako, then open it once."
            ),
            StartError::TimedOut(limit) => {
                write!(
                    formatter,
                    "takod didn't start in {} seconds.",
                    limit.as_secs()
                )
            }
        }
    }
}

impl std::error::Error for StartError {}

pub fn connect_or_start(socket: &Path, launcher: &dyn Launcher) -> Result<Client, StartError> {
    connect_or_start_within(socket, launcher, START_LIMIT)
}

pub fn connect_or_start_within(
    socket: &Path,
    launcher: &dyn Launcher,
    limit: Duration,
) -> Result<Client, StartError> {
    match Client::connect(socket) {
        Ok(client) => return Ok(client),
        Err(error) if !means_not_running(&error) => return Err(StartError::Connect(error)),
        Err(_) => {}
    }
    start(launcher)?;
    wait_for_takod(socket, limit)
}

pub fn means_not_running(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        ErrorKind::NotFound | ErrorKind::ConnectionRefused
    )
}

pub fn wait_until_quit(tako_home: &Path, limit: Duration) -> bool {
    let started = Instant::now();
    while takod_holds_the_lock(tako_home) {
        if started.elapsed() >= limit {
            return false;
        }
        thread::sleep(RETRY_EVERY);
    }
    true
}

fn takod_holds_the_lock(tako_home: &Path) -> bool {
    let Ok(lock) = File::open(home::lock_path(tako_home)) else {
        return false;
    };
    matches!(lock.try_lock_shared(), Err(TryLockError::WouldBlock))
}

fn start(launcher: &dyn Launcher) -> Result<(), StartError> {
    match launcher.start_takod() {
        Ok(()) => Ok(()),
        Err(LaunchError::NotRegistered) => launcher.open_app().map_err(StartError::NoApp),
        Err(error) => Err(StartError::Launch(error)),
    }
}

fn wait_for_takod(socket: &Path, limit: Duration) -> Result<Client, StartError> {
    let started = Instant::now();
    loop {
        match Client::connect(socket) {
            Ok(client) => return Ok(client),
            Err(error) if !means_not_running(&error) => return Err(StartError::Connect(error)),
            Err(_) if started.elapsed() >= limit => return Err(StartError::TimedOut(limit)),
            Err(_) => thread::sleep(RETRY_EVERY),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::os::unix::net::UnixListener;
    use std::path::PathBuf;

    use tempfile::TempDir;

    use super::*;

    #[derive(Default)]
    struct RecordingLauncher {
        start_result: Option<LaunchError>,
        open_result: Option<LaunchError>,
        calls: RefCell<Vec<&'static str>>,
    }

    impl Launcher for RecordingLauncher {
        fn start_takod(&self) -> Result<(), LaunchError> {
            self.calls.borrow_mut().push("start_takod");
            self.start_result.clone().map_or(Ok(()), Err)
        }

        fn open_app(&self) -> Result<(), LaunchError> {
            self.calls.borrow_mut().push("open_app");
            self.open_result.clone().map_or(Ok(()), Err)
        }
    }

    fn short_wait() -> Duration {
        Duration::from_millis(120)
    }

    fn missing_socket() -> (TempDir, PathBuf) {
        let folder = tempfile::Builder::new().prefix("tako-").tempdir().unwrap();
        let socket = folder.path().join("takod.sock");
        (folder, socket)
    }

    #[test]
    fn a_running_takod_needs_no_start() {
        let (_folder, socket) = missing_socket();
        let _listener = UnixListener::bind(&socket).unwrap();
        let launcher = RecordingLauncher::default();
        assert!(connect_or_start_within(&socket, &launcher, short_wait()).is_ok());
        assert!(launcher.calls.borrow().is_empty());
    }

    #[test]
    fn a_missing_takod_is_started_then_waited_for() {
        let (_folder, socket) = missing_socket();
        let launcher = RecordingLauncher::default();
        let result = connect_or_start_within(&socket, &launcher, short_wait());
        assert!(matches!(result, Err(StartError::TimedOut(_))));
        assert_eq!(*launcher.calls.borrow(), ["start_takod"]);
    }

    #[test]
    fn an_unregistered_takod_opens_the_app() {
        let (_folder, socket) = missing_socket();
        let launcher = RecordingLauncher {
            start_result: Some(LaunchError::NotRegistered),
            ..RecordingLauncher::default()
        };
        let _ = connect_or_start_within(&socket, &launcher, short_wait());
        assert_eq!(*launcher.calls.borrow(), ["start_takod", "open_app"]);
    }

    #[test]
    fn a_missing_app_is_a_clear_error() {
        let (_folder, socket) = missing_socket();
        let launcher = RecordingLauncher {
            start_result: Some(LaunchError::NotRegistered),
            open_result: Some(LaunchError::Failed("no app with that bundle ID".into())),
            ..RecordingLauncher::default()
        };
        let Err(error) = connect_or_start_within(&socket, &launcher, short_wait()) else {
            panic!("takod started with no app");
        };
        assert!(matches!(error, StartError::NoApp(_)));
        assert!(
            error
                .to_string()
                .contains("Install tako, then open it once.")
        );
    }

    #[test]
    fn a_failed_launch_stops_at_once() {
        let (_folder, socket) = missing_socket();
        let launcher = RecordingLauncher {
            start_result: Some(LaunchError::Failed("Input/output error".into())),
            ..RecordingLauncher::default()
        };
        let error = connect_or_start_within(&socket, &launcher, Duration::from_secs(60));
        assert!(matches!(error, Err(StartError::Launch(_))));
    }

    #[test]
    fn a_held_lock_means_takod_hasnt_quit() {
        let (folder, _socket) = missing_socket();
        let lock = File::create(home::lock_path(folder.path())).unwrap();
        lock.lock().unwrap();
        assert!(!wait_until_quit(folder.path(), short_wait()));
        drop(lock);
        assert!(wait_until_quit(folder.path(), short_wait()));
    }

    #[test]
    fn no_lock_file_means_takod_quit() {
        let (folder, _socket) = missing_socket();
        assert!(wait_until_quit(folder.path(), Duration::ZERO));
    }

    #[test]
    fn the_wait_ends_with_the_limit_in_seconds() {
        let error = StartError::TimedOut(START_LIMIT);
        assert_eq!(error.to_string(), "takod didn't start in 3 seconds.");
    }
}
