use std::fs::{self, DirBuilder, File, OpenOptions, Permissions, TryLockError};
use std::io;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::Path;

use tako_protocol::home;
use tokio::net::UnixListener;

use crate::error::ServeError;

pub const HOME_MODE: u32 = 0o700;
pub const FILE_MODE: u32 = 0o600;

pub fn prepare_home(home: &Path) -> Result<(), ServeError> {
    let fail = |error| ServeError::Home(home.to_path_buf(), error);
    DirBuilder::new()
        .recursive(true)
        .mode(HOME_MODE)
        .create(home)
        .map_err(fail)?;
    fs::set_permissions(home, Permissions::from_mode(HOME_MODE)).map_err(fail)
}

pub fn take_lock(home: &Path) -> Result<File, ServeError> {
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
        Ok(()) => Ok(lock),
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
    remove_stale_socket(&path).map_err(fail)?;
    let listener = UnixListener::bind(&path).map_err(fail)?;
    fs::set_permissions(&path, Permissions::from_mode(FILE_MODE)).map_err(fail)?;
    Ok(listener)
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
    use std::os::unix::fs::MetadataExt;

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
    fn refuses_a_socket_path_over_103_bytes() {
        let parent = tempfile::tempdir().unwrap();
        let long_home = parent.path().join("a".repeat(home::MAX_SOCKET_PATH_BYTES));
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_io()
            .build()
            .unwrap();
        let _guard = runtime.enter();
        assert!(matches!(
            bind_socket(&long_home),
            Err(ServeError::SocketPathTooLong(_))
        ));
    }
}
