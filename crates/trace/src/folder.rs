use std::env;
use std::ffi::OsString;
use std::path::PathBuf;

use tako_protocol::home::HOME_VARIABLE;

pub const LOGS_IN_TAKO_HOME: &str = "logs";

#[cfg(target_os = "macos")]
const LOGS_IN_USER_HOME: &str = "Library/Logs/tako";

#[cfg(not(target_os = "macos"))]
const LOGS_IN_USER_HOME: &str = ".local/state/tako/logs";

pub fn logs_folder() -> Option<PathBuf> {
    logs_folder_from(env::var_os(HOME_VARIABLE), env::home_dir())
}

pub fn logs_folder_from(
    tako_home: Option<OsString>,
    user_home: Option<PathBuf>,
) -> Option<PathBuf> {
    match tako_home {
        Some(folder) if !folder.is_empty() => Some(PathBuf::from(folder).join(LOGS_IN_TAKO_HOME)),
        _ => user_home.map(|home| home.join(LOGS_IN_USER_HOME)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tako_home_keeps_its_logs_inside() {
        let folder = logs_folder_from(Some("/srv/tako".into()), Some("/home/example".into()));
        assert_eq!(folder, Some(PathBuf::from("/srv/tako/logs")));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_default_is_the_macos_logs_folder() {
        let folder = logs_folder_from(None, Some("/Users/example".into()));
        assert_eq!(
            folder,
            Some(PathBuf::from("/Users/example/Library/Logs/tako"))
        );
    }

    #[test]
    fn an_empty_tako_home_is_ignored() {
        let folder = logs_folder_from(Some("".into()), Some("/home/example".into()));
        assert_eq!(
            folder,
            Some(PathBuf::from("/home/example").join(LOGS_IN_USER_HOME))
        );
    }
}
