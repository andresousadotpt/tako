use std::fs::{self, DirBuilder, File, OpenOptions, Permissions, TryLockError};
use std::io;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::Path;

use tako_protocol::home;
use tokio::net::{UnixListener, UnixSocket};

use crate::error::ServeError;

pub const HOME_MODE: u32 = 0o700;
pub const FILE_MODE: u32 = 0o600;
const UNFINISHED_SOCKET: &str = "takod.new";
const WAITING_CONNECTIONS: u32 = 1024;

pub fn prepare_home(home: &Path) -> Result<(), ServeError> {
    let fail = |error| ServeError::Home(home.to_path_buf(), error);
    DirBuilder::new()
        .recursive(true)
        .mode(HOME_MODE)
        .create(home)
        .map_err(fail)?;
    fs::set_permissions(home, Permissions::from_mode(HOME_MODE)).map_err(fail)
}

pub struct HomeLock(File);

impl Drop for HomeLock {
    fn drop(&mut self) {
        if let Err(error) = self.0.unlock() {
            tracing::warn!("can't release takod's lock: {error}");
        }
    }
}

pub fn take_lock(home: &Path) -> Result<HomeLock, ServeError> {
    let path = home::lock_path(home);
    let fail = |error| ServeError::Lock(path.clone(), error);
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .mode(FILE_MODE)
        .open(&path)
        .map_err(fail)?;
    match lock.try_lock() {
        Ok(()) => Ok(HomeLock(lock)),
        Err(TryLockError::WouldBlock) => Err(ServeError::AlreadyRunning),
        Err(TryLockError::Error(error)) => Err(fail(error)),
    }
}

pub fn bind_socket(home: &Path) -> Result<UnixListener, ServeError> {
    let path = home::socket_path(home);
    if !home::socket_path_fits(&path) {
        return Err(ServeError::SocketPathTooLong(path));
    }
    let fail = |error| ServeError::Socket(path.clone(), error);
    listen_at(&path, &home.join(UNFINISHED_SOCKET)).map_err(fail)
}

fn listen_at(path: &Path, unfinished: &Path) -> io::Result<UnixListener> {
    remove_stale_socket(unfinished)?;
    let socket = UnixSocket::new_stream()?;
    socket.bind(unfinished)?;
    fs::set_permissions(unfinished, Permissions::from_mode(FILE_MODE))?;
    fs::rename(unfinished, path)?;
    socket.listen(WAITING_CONNECTIONS)
}

pub fn remove_socket(home: &Path) {
    let _ = remove_stale_socket(&home::socket_path(home));
}

fn remove_stale_socket(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::os::unix::fs::MetadataExt;
    use std::os::unix::net::UnixStream;
    use std::sync::mpsc::{self, Receiver, TryRecvError};
    use std::thread;
    use std::time::Duration;

    use super::*;

    fn mode(path: &Path) -> u32 {
        fs::metadata(path).unwrap().mode() & 0o777
    }

    #[test]
    fn makes_the_home_folder_0700() {
        let parent = tempfile::tempdir().unwrap();
        let home = parent.path().join("home");
        prepare_home(&home).unwrap();
        assert_eq!(mode(&home), HOME_MODE);
    }

    #[test]
    fn sets_an_open_home_folder_to_0700() {
        let parent = tempfile::tempdir().unwrap();
        let home = parent.path().join("home");
        DirBuilder::new().mode(0o755).create(&home).unwrap();
        prepare_home(&home).unwrap();
        assert_eq!(mode(&home), HOME_MODE);
    }

    #[test]
    fn a_held_lock_means_already_running() {
        let home = tempfile::tempdir().unwrap();
        let _held = take_lock(home.path()).unwrap();
        assert!(matches!(
            take_lock(home.path()),
            Err(ServeError::AlreadyRunning)
        ));
        assert_eq!(mode(&home::lock_path(home.path())), FILE_MODE);
    }

    #[test]
    fn a_released_lock_can_be_taken_again() {
        let home = tempfile::tempdir().unwrap();
        drop(take_lock(home.path()).unwrap());
        assert!(take_lock(home.path()).is_ok());
    }

    #[test]
    fn a_released_lock_is_free_while_a_copy_of_its_file_is_open() {
        let home = tempfile::tempdir().unwrap();
        let lock = take_lock(home.path()).unwrap();
        let _copy = lock.0.try_clone().unwrap();
        drop(lock);
        assert!(take_lock(home.path()).is_ok());
    }

    fn io_runtime() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_current_thread()
            .enable_io()
            .build()
            .unwrap()
    }

    fn modes_seen_during(path: &Path, starts: &Receiver<()>) -> BTreeSet<u32> {
        let mut seen = BTreeSet::new();
        while starts.try_recv() != Err(TryRecvError::Disconnected) {
            seen.extend(fs::metadata(path).map(|socket| socket.mode() & 0o777));
        }
        seen
    }

    #[test]
    fn the_socket_never_has_another_mode() {
        const STARTS: usize = 2000;
        let home = tempfile::tempdir().unwrap();
        let path = home::socket_path(home.path());
        let runtime = io_runtime();
        let _guard = runtime.enter();
        let seen = thread::scope(|scope| {
            let (still_starting, starts) = mpsc::channel::<()>();
            let path = &path;
            let watcher = scope.spawn(move || modes_seen_during(path, &starts));
            for _ in 0..STARTS {
                drop(bind_socket(home.path()).unwrap());
                remove_socket(home.path());
            }
            let _listener = bind_socket(home.path()).unwrap();
            thread::sleep(Duration::from_millis(50));
            drop(still_starting);
            watcher.join().unwrap()
        });
        assert_eq!(seen, BTreeSet::from([FILE_MODE]));
    }

    #[test]
    fn a_start_replaces_the_sockets_a_crash_left() {
        let home = tempfile::tempdir().unwrap();
        let path = home::socket_path(home.path());
        let unfinished = home.path().join(UNFINISHED_SOCKET);
        for stale in [&path, &unfinished] {
            drop(std::os::unix::net::UnixListener::bind(stale).unwrap());
        }
        let runtime = io_runtime();
        let _guard = runtime.enter();
        let _listener = bind_socket(home.path()).unwrap();
        assert!(UnixStream::connect(&path).is_ok());
        assert!(!unfinished.exists());
    }

    #[test]
    fn refuses_a_socket_path_over_103_bytes() {
        let parent = tempfile::tempdir().unwrap();
        let long_home = parent.path().join("a".repeat(home::MAX_SOCKET_PATH_BYTES));
        let runtime = io_runtime();
        let _guard = runtime.enter();
        assert!(matches!(
            bind_socket(&long_home),
            Err(ServeError::SocketPathTooLong(_))
        ));
    }
}
