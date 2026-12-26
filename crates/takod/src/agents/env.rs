use std::env;
use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use super::run::run_within;

pub const LOGIN_SHELL_LIMIT: Duration = Duration::from_secs(10);
pub const PRINT_PATH: &str = "printf %s \"$PATH\"";
pub const FALLBACK_FOLDERS: [&str; 2] = ["/opt/homebrew/bin", "/usr/local/bin"];
pub const USER_BIN: &str = ".local/bin";
const EXECUTABLE: u32 = 0o111;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AgentEnvSetup {
    pub shell: Option<PathBuf>,
    pub launch_path: OsString,
    pub user_home: Option<PathBuf>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AgentEnv {
    pub path: OsString,
    pub lacks_your_shells_path: bool,
}

impl AgentEnv {
    pub fn read(setup: &AgentEnvSetup) -> AgentEnv {
        AgentEnv::read_within(setup, LOGIN_SHELL_LIMIT)
    }

    fn read_within(setup: &AgentEnvSetup, limit: Duration) -> AgentEnv {
        let shell = setup.shell.as_deref();
        match shell.and_then(|shell| login_shell_path(shell, limit)) {
            Some(path) => AgentEnv {
                path,
                lacks_your_shells_path: false,
            },
            None => AgentEnv::without_your_shell(setup),
        }
    }

    pub fn without_your_shell(setup: &AgentEnvSetup) -> AgentEnv {
        AgentEnv {
            path: fallback_path(setup),
            lacks_your_shells_path: setup.shell.is_some(),
        }
    }

    pub fn why_it_cant_find(&self, program: &str) -> Option<String> {
        self.lacks_your_shells_path
            .then(|| format!("tako can't find {program}: it couldn't read your shell's PATH"))
    }

    pub fn find(&self, program: &Path) -> Option<PathBuf> {
        if program.is_absolute() {
            return is_executable(program).then(|| program.to_path_buf());
        }
        if program.components().count() != 1 {
            return None;
        }
        env::split_paths(&self.path)
            .map(|folder| folder.join(program))
            .find(|candidate| is_executable(candidate))
    }
}

fn login_shell_path(shell: &Path, limit: Duration) -> Option<OsString> {
    let mut command = Command::new(shell);
    command.args(["-l", "-c", PRINT_PATH]);
    let finished = run_within(&mut command, limit)
        .inspect_err(|error| tracing::warn!(?error, "can't read the login shell's PATH"))
        .ok()?;
    let path = finished.stdout.lines().last()?.trim().to_string();
    (finished.status.success() && !path.is_empty()).then(|| OsString::from(path))
}

fn fallback_path(setup: &AgentEnvSetup) -> OsString {
    let mut folders: Vec<PathBuf> = env::split_paths(&setup.launch_path).collect();
    let extra = FALLBACK_FOLDERS
        .iter()
        .map(PathBuf::from)
        .chain(setup.user_home.iter().map(|home| home.join(USER_BIN)));
    for folder in extra {
        if !folders.contains(&folder) {
            folders.push(folder);
        }
    }
    env::join_paths(folders).unwrap_or_default()
}

pub fn is_executable(path: &Path) -> bool {
    fs::metadata(path)
        .is_ok_and(|metadata| metadata.is_file() && metadata.permissions().mode() & EXECUTABLE != 0)
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    const TEST_LIMIT: Duration = Duration::from_secs(60);

    fn script(folder: &Path, name: &str, body: &str) -> PathBuf {
        let path = folder.join(name);
        fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    #[test]
    fn reads_the_path_from_the_login_shell() {
        let folder = tempfile::tempdir().unwrap();
        let shell = script(
            folder.path(),
            "shell",
            "echo 'Welcome'\nprintf %s /login/bin:/usr/bin",
        );
        let setup = AgentEnvSetup {
            shell: Some(shell),
            ..AgentEnvSetup::default()
        };
        assert_eq!(
            AgentEnv::read_within(&setup, TEST_LIMIT).path,
            "/login/bin:/usr/bin"
        );
    }

    #[test]
    fn falls_back_when_the_shell_fails() {
        let folder = tempfile::tempdir().unwrap();
        let shell = script(folder.path(), "shell", "exit 1");
        let setup = AgentEnvSetup {
            shell: Some(shell),
            launch_path: OsString::from("/usr/bin:/bin"),
            user_home: Some(PathBuf::from("/Users/example")),
        };
        let env = AgentEnv::read(&setup);
        assert_eq!(
            env.path,
            "/usr/bin:/bin:/opt/homebrew/bin:/usr/local/bin:/Users/example/.local/bin"
        );
        assert_eq!(
            env.why_it_cant_find("Node").as_deref(),
            Some("tako can't find Node: it couldn't read your shell's PATH")
        );
    }

    #[test]
    fn falls_back_with_no_shell() {
        let setup = AgentEnvSetup {
            launch_path: OsString::from("/usr/local/bin"),
            ..AgentEnvSetup::default()
        };
        let env = AgentEnv::read(&setup);
        assert_eq!(env.path, "/usr/local/bin:/opt/homebrew/bin");
        assert_eq!(env.why_it_cant_find("Node"), None);
    }

    #[test]
    fn finds_a_program_on_the_path() {
        let folder = tempfile::tempdir().unwrap();
        let program = script(folder.path(), "agent", "true");
        let agent_env = AgentEnv {
            path: env::join_paths(["/no/such/folder", folder.path().to_str().unwrap()]).unwrap(),
            ..AgentEnv::default()
        };
        assert_eq!(agent_env.find(Path::new("agent")), Some(program.clone()));
        assert_eq!(agent_env.find(&program), Some(program));
        assert_eq!(agent_env.find(Path::new("missing")), None);
    }

    #[test]
    fn skips_a_file_that_isnt_executable() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join("agent"), "text").unwrap();
        let agent_env = AgentEnv {
            path: folder.path().as_os_str().to_os_string(),
            ..AgentEnv::default()
        };
        assert_eq!(agent_env.find(Path::new("agent")), None);
    }
}
