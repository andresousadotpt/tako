use std::env;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

pub const HOME_VARIABLE: &str = "TAKO_HOME";
pub const HOME_FOLDER: &str = ".tako";
pub const SOCKET_FILE: &str = "takod.sock";
pub const LOCK_FILE: &str = "takod.lock";
pub const MAX_SOCKET_PATH_BYTES: usize = 103;

pub fn tako_home() -> Option<PathBuf> {
    home_from(env::var_os(HOME_VARIABLE), env::home_dir())
}

pub fn home_from(tako_home: Option<OsString>, user_home: Option<PathBuf>) -> Option<PathBuf> {
    match tako_home {
        Some(folder) if !folder.is_empty() => Some(PathBuf::from(folder)),
        _ => user_home.map(|home| home.join(HOME_FOLDER)),
    }
}

pub fn socket_path(home: &Path) -> PathBuf {
    home.join(SOCKET_FILE)
}

pub fn lock_path(home: &Path) -> PathBuf {
    home.join(LOCK_FILE)
}

pub fn socket_path_fits(socket: &Path) -> bool {
    socket.as_os_str().len() <= MAX_SOCKET_PATH_BYTES
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tako_home_variable_wins() {
        let home = home_from(Some("/srv/tako".into()), Some("/home/example".into()));
        assert_eq!(home, Some(PathBuf::from("/srv/tako")));
    }

    #[test]
    fn default_home_is_dot_tako_in_the_user_home() {
        let home = home_from(None, Some("/home/example".into()));
        assert_eq!(home, Some(PathBuf::from("/home/example/.tako")));
    }

    #[test]
    fn an_empty_tako_home_variable_is_ignored() {
        let home = home_from(Some("".into()), Some("/home/example".into()));
        assert_eq!(home, Some(PathBuf::from("/home/example/.tako")));
    }

    #[test]
    fn socket_path_fits_at_103_bytes_and_not_104() {
        let fits = PathBuf::from(format!("/{}", "a".repeat(102)));
        let too_long = PathBuf::from(format!("/{}", "a".repeat(103)));
        assert!(socket_path_fits(&fits));
        assert!(!socket_path_fits(&too_long));
    }
}
