use std::fmt;
use std::io;
use std::path::PathBuf;

use tako_protocol::home::MAX_SOCKET_PATH_BYTES;

#[derive(Debug)]
pub enum ServeError {
    Runtime(io::Error),
    Home(PathBuf, io::Error),
    Lock(PathBuf, io::Error),
    AlreadyRunning,
    SocketPathTooLong(PathBuf),
    Socket(PathBuf, io::Error),
    Layout(PathBuf, io::Error),
}

impl fmt::Display for ServeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ServeError::Runtime(error) => write!(formatter, "can't start the runtime: {error}"),
            ServeError::Home(path, error) => {
                write!(
                    formatter,
                    "can't set up the home folder {}: {error}",
                    path.display()
                )
            }
            ServeError::Lock(path, error) => {
                write!(formatter, "can't take the lock {}: {error}", path.display())
            }
            ServeError::AlreadyRunning => formatter.write_str("another takod already runs"),
            ServeError::SocketPathTooLong(path) => write!(
                formatter,
                "the socket path {} is {} bytes, over the limit of {MAX_SOCKET_PATH_BYTES}",
                path.display(),
                path.as_os_str().len()
            ),
            ServeError::Socket(path, error) => {
                write!(formatter, "can't listen on {}: {error}", path.display())
            }
            ServeError::Layout(path, error) => {
                write!(formatter, "can't create {}: {error}", path.display())
            }
        }
    }
}

impl std::error::Error for ServeError {}

pub fn without_code(error: &io::Error) -> String {
    let text = error.to_string();
    match text.split_once(" (os error") {
        Some((reason, _)) => reason.to_string(),
        None => text,
    }
}
