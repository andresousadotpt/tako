use std::env;
use std::ffi::OsString;
use std::fs;
use std::io::{self, Read, Seek};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use super::run::{RunError, wait_within};

pub const LOGIN_SHELL_LIMIT: Duration = Duration::from_secs(10);
pub const PATH_MARK: &str = "tako-path:";
const PRINT_PATH: &str = "printf '\\ntako-path:%s\\n' \"$PATH\"";
const LIKE_YOUR_TERMINAL: &[&str] = &["-l", "-i", "-c"];
const WITH_ONLY_YOUR_LOGIN_FILES: &[&str] = &["-l", "-c"];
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
        match shell.and_then(|shell| your_shells_path(shell, limit)) {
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

fn your_shells_path(shell: &Path, limit: Duration) -> Option<OsString> {
    [LIKE_YOUR_TERMINAL, WITH_ONLY_YOUR_LOGIN_FILES]
        .iter()
        .find_map(|options| path_from(shell, options, limit))
}

fn path_from(shell: &Path, options: &[&str], limit: Duration) -> Option<OsString> {
    let printed = print_path(shell, options, limit)
        .inspect_err(|error| tracing::warn!(?error, ?options, "can't read your shell's PATH"))
        .ok()?;
    let path = printed
        .lines()
        .rev()
        .find_map(|line| line.strip_prefix(PATH_MARK))?
        .trim();
    (!path.is_empty()).then(|| OsString::from(path))
}

fn print_path(shell: &Path, options: &[&str], limit: Duration) -> Result<String, RunError> {
    let mut output = tempfile::tempfile().map_err(RunError::Start)?;
    let stdout = output.try_clone().map_err(RunError::Start)?;
    let mut command = Command::new(shell);
    command
        .args(options)
        .arg(PRINT_PATH)
        .stdin(Stdio::null())
        .stdout(stdout)
        .stderr(Stdio::null());
    away_from_the_terminal(&mut command);
    let mut child = command.spawn().map_err(RunError::Start)?;
    wait_within(&mut child, limit)?;
    let mut printed = Vec::new();
    output
        .rewind()
        .and_then(|()| output.read_to_end(&mut printed))
        .map_err(RunError::Start)?;
    Ok(String::from_utf8_lossy(&printed).into_owned())
}

fn away_from_the_terminal(command: &mut Command) {
    unsafe {
        command.pre_exec(start_a_session);
    }
}

fn start_a_session() -> io::Result<()> {
    match unsafe { libc::setsid() } {
        -1 => Err(io::Error::last_os_error()),
        _ => Ok(()),
    }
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
    use std::time::Instant;

    use super::*;

    const TEST_LIMIT: Duration = Duration::from_secs(60);

    fn script(folder: &Path, name: &str, body: &str) -> PathBuf {
        let path = folder.join(name);
        fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    fn path_of(folder: &Path, shell: &str) -> OsString {
        let setup = AgentEnvSetup {
            shell: Some(script(folder, "shell", shell)),
            ..AgentEnvSetup::default()
        };
        AgentEnv::read_within(&setup, TEST_LIMIT).path
    }

    #[test]
    fn reads_the_path_between_what_your_shell_prints() {
        let folder = tempfile::tempdir().unwrap();
        let shell = "echo 'Welcome'\necho tako-path:/login/bin:/usr/bin\necho 'Bye'";
        assert_eq!(path_of(folder.path(), shell), "/login/bin:/usr/bin");
    }

    #[test]
    fn reads_the_path_that_zshrc_sets() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join(".zprofile"), "PATH=/zprofile:$PATH\n").unwrap();
        fs::write(folder.path().join(".zshrc"), "PATH=/zshrc:$PATH\n").unwrap();
        let zsh = format!("ZDOTDIR='{}' exec /bin/zsh \"$@\"", folder.path().display());
        let path = path_of(folder.path(), &zsh).into_string().unwrap();
        let folders: Vec<_> = path.split(':').collect();
        assert_eq!(folders[0], "/zshrc", "{path}");
        assert!(folders.contains(&"/zprofile"), "{path}");
    }

    #[test]
    fn a_shell_that_fails_like_your_terminal_still_gives_its_login_path() {
        let folder = tempfile::tempdir().unwrap();
        let shell = "[ \"$2\" = -i ] && exit 1\necho tako-path:/login/bin";
        assert_eq!(path_of(folder.path(), shell), "/login/bin");
    }

    #[test]
    fn a_program_your_shell_leaves_running_doesnt_hold_up_the_path() {
        let folder = tempfile::tempdir().unwrap();
        let shell = "/bin/sleep 20 &\necho tako-path:/login/bin";
        let started = Instant::now();
        assert_eq!(path_of(folder.path(), shell), "/login/bin");
        assert!(started.elapsed() < Duration::from_secs(15));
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
