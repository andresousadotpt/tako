mod confined;
#[cfg(any(target_os = "macos", test))]
mod render;
#[cfg(target_os = "macos")]
mod seatbelt;

use std::ffi::OsString;
use std::fmt;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

pub use self::confined::Confined;
#[cfg(target_os = "macos")]
pub use self::render::{Rendered, escape_regex, render};
#[cfg(target_os = "macos")]
pub use self::seatbelt::{CHECK_LIMIT, SANDBOX_EXEC, Seatbelt};

pub trait Sandbox: fmt::Debug + Send + Sync {
    fn check(&self) -> SandboxState;
    fn wrap(&self, command: Command, policy: &SandboxPolicy) -> Result<Command, SandboxError>;
    fn failed_to_start(&self, stderr: &str) -> bool;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SandboxState {
    Ready,
    Missing(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub env: Vec<(String, OsString)>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SandboxPolicy {
    pub profile_file: PathBuf,
    pub writes: Vec<PathRule>,
    pub never_links: Vec<PathBuf>,
    pub protect: Vec<PathRule>,
    pub except: Vec<PathRule>,
    pub hidden: Vec<PathRule>,
    pub hidden_names: Vec<String>,
    pub readable: Vec<PathBuf>,
    pub folders: Vec<PathBuf>,
    pub blocked_sockets: Vec<PathBuf>,
    pub outside: Outside,
    pub env: Vec<(String, String)>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Outside {
    #[default]
    Open,
    Closed,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum PathRule {
    Folder(PathBuf),
    Prefix(PathBuf),
    File(PathBuf),
}

#[derive(Debug)]
pub enum SandboxError {
    Unavailable,
    BadPath(PathBuf),
    NotUnicode(PathBuf),
    Write { file: PathBuf, error: io::Error },
    NoSocketFolder { socket: PathBuf, error: io::Error },
}

impl PathRule {
    pub fn path(&self) -> &Path {
        match self {
            Self::Folder(path) | Self::Prefix(path) | Self::File(path) => path,
        }
    }
}

#[cfg(target_os = "macos")]
pub fn of_this_system() -> Arc<dyn Sandbox> {
    Arc::new(Seatbelt::default())
}

#[cfg(not(target_os = "macos"))]
pub fn of_this_system() -> Arc<dyn Sandbox> {
    Arc::new(NoSandbox)
}

#[derive(Debug)]
pub struct NoSandbox;

impl Sandbox for NoSandbox {
    fn check(&self) -> SandboxState {
        SandboxState::Missing("This system has none.".to_string())
    }

    fn wrap(&self, _: Command, _: &SandboxPolicy) -> Result<Command, SandboxError> {
        Err(SandboxError::Unavailable)
    }

    fn failed_to_start(&self, _: &str) -> bool {
        false
    }
}

pub fn device_writes() -> Vec<PathRule> {
    vec![
        PathRule::File(PathBuf::from("/dev/null")),
        PathRule::File(PathBuf::from("/dev/zero")),
        PathRule::File(PathBuf::from("/dev/dtracehelper")),
        PathRule::File(PathBuf::from("/dev/tty")),
        PathRule::Prefix(PathBuf::from("/dev/fd/")),
    ]
}

pub fn terminal_devices() -> PathRule {
    PathRule::Prefix(PathBuf::from("/dev/ttys"))
}

pub fn checked_path(path: &Path) -> Result<&str, SandboxError> {
    let climbs = path
        .components()
        .any(|component| component == Component::ParentDir);
    if !path.is_absolute() || climbs {
        return Err(SandboxError::BadPath(path.to_path_buf()));
    }
    path.to_str()
        .ok_or_else(|| SandboxError::NotUnicode(path.to_path_buf()))
}

impl fmt::Display for SandboxError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unavailable => formatter.write_str("tako's sandbox isn't available."),
            Self::BadPath(path) => write!(
                formatter,
                "tako's sandbox needs a full path with no `..`, but got {}.",
                path.display()
            ),
            Self::NotUnicode(path) => write!(
                formatter,
                "tako's sandbox can't use {}: the path isn't UTF-8.",
                path.display()
            ),
            Self::Write { file, error } => write!(
                formatter,
                "Can't write the sandbox profile to {}: {error}.",
                file.display()
            ),
            Self::NoSocketFolder { socket, error } => write!(
                formatter,
                "tako's sandbox can't find the folder of {}: {error}.",
                socket.display()
            ),
        }
    }
}

impl std::error::Error for SandboxError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_path_passes() {
        assert_eq!(
            checked_path(Path::new("/private/var/a b")).unwrap(),
            "/private/var/a b"
        );
    }

    #[test]
    fn a_relative_path_is_refused() {
        assert!(matches!(
            checked_path(Path::new("worktree")),
            Err(SandboxError::BadPath(_))
        ));
    }

    #[test]
    fn a_path_that_climbs_is_refused() {
        assert!(matches!(
            checked_path(Path::new("/tmp/../etc")),
            Err(SandboxError::BadPath(_))
        ));
    }

    #[test]
    fn device_writes_are_full_paths() {
        for rule in device_writes() {
            assert!(checked_path(rule.path()).is_ok(), "{rule:?}");
        }
    }
}
