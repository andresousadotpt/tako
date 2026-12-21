use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::{self, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use super::render::render;
use super::{Command, Sandbox, SandboxError, SandboxPolicy, SandboxState, checked_path};

pub const SANDBOX_EXEC: &str = "/usr/bin/sandbox-exec";
pub const CHECK_LIMIT: Duration = Duration::from_secs(2);
const CHECK_POLL: Duration = Duration::from_millis(20);
const CHECK_PROFILE: &str = "(version 1)(allow default)";
const CHECK_PROGRAM: &str = "/usr/bin/true";
const START_FAILURE_SIGN: &str = "sandbox-exec:";
const PROFILE_MODE: u32 = 0o600;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seatbelt {
    program: PathBuf,
    check_limit: Duration,
}

impl Default for Seatbelt {
    fn default() -> Self {
        Self::at(PathBuf::from(SANDBOX_EXEC))
    }
}

impl Seatbelt {
    pub fn at(program: PathBuf) -> Self {
        Self {
            program,
            check_limit: CHECK_LIMIT,
        }
    }

    pub fn with_check_limit(self, check_limit: Duration) -> Self {
        Self {
            check_limit,
            ..self
        }
    }
}

impl Sandbox for Seatbelt {
    fn check(&self) -> SandboxState {
        match run_check(&self.program, self.check_limit) {
            Ok(()) => SandboxState::Ready,
            Err(reason) => SandboxState::Missing(reason),
        }
    }

    fn wrap(&self, command: Command, policy: &SandboxPolicy) -> Result<Command, SandboxError> {
        let rendered = render(&with_real_sockets(policy)?)?;
        let profile_file = checked_path(&policy.profile_file)?;
        let program = checked_path(&command.program)?.to_string();
        write_profile(&policy.profile_file, &rendered.text)?;
        let mut args = vec!["-f".to_string(), profile_file.to_string()];
        for (name, value) in rendered.params {
            args.push("-D".to_string());
            args.push(format!("{name}={value}"));
        }
        args.push("--".to_string());
        args.push(program);
        args.extend(command.args);
        let mut env = command.env;
        env.extend(
            policy
                .env
                .iter()
                .map(|(name, value)| (name.clone(), value.into())),
        );
        Ok(Command {
            program: self.program.clone(),
            args,
            env,
        })
    }

    fn failed_to_start(&self, stderr: &str) -> bool {
        stderr
            .lines()
            .any(|line| line.starts_with(START_FAILURE_SIGN))
    }
}

fn with_real_sockets(policy: &SandboxPolicy) -> Result<SandboxPolicy, SandboxError> {
    let blocked_sockets = policy
        .blocked_sockets
        .iter()
        .map(|socket| real_socket(socket))
        .collect::<Result<_, _>>()?;
    Ok(SandboxPolicy {
        blocked_sockets,
        ..policy.clone()
    })
}

fn real_socket(socket: &Path) -> Result<PathBuf, SandboxError> {
    checked_path(socket)?;
    let (Some(folder), Some(name)) = (socket.parent(), socket.file_name()) else {
        return Err(SandboxError::BadPath(socket.to_path_buf()));
    };
    let real_folder = folder
        .canonicalize()
        .map_err(|error| SandboxError::NoSocketFolder {
            socket: socket.to_path_buf(),
            error,
        })?;
    Ok(real_folder.join(name))
}

fn write_profile(file: &Path, text: &str) -> Result<(), SandboxError> {
    let failed = |error| SandboxError::Write {
        file: file.to_path_buf(),
        error,
    };
    match fs::remove_file(file) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(failed(error)),
        _ => {}
    }
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(PROFILE_MODE)
        .open(file)
        .and_then(|mut opened| opened.write_all(text.as_bytes()))
        .map_err(failed)
}

fn run_check(program: &Path, limit: Duration) -> Result<(), String> {
    let mut child = process::Command::new(program)
        .args(["-p", CHECK_PROFILE, CHECK_PROGRAM])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("Can't run {}: {error}.", program.display()))?;
    let deadline = Instant::now() + limit;
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(status)) => {
                return Err(format!("{} stopped with {status}.", program.display()));
            }
            Ok(None) if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!(
                    "{} didn't finish within {} seconds.",
                    program.display(),
                    limit.as_secs()
                ));
            }
            Ok(None) => thread::sleep(CHECK_POLL),
            Err(error) => return Err(format!("Can't wait for {}: {error}.", program.display())),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::os::unix::fs::{PermissionsExt, symlink};

    use super::*;
    use crate::sandbox::PathRule;

    const TEST_LIMIT: Duration = Duration::from_secs(60);

    fn policy(folder: &Path) -> SandboxPolicy {
        SandboxPolicy {
            profile_file: folder.join("sandbox.sb"),
            writes: vec![PathRule::Folder(folder.join("tmp"))],
            env: vec![("TMPDIR".to_string(), "/private/var/t/tmp".to_string())],
            ..SandboxPolicy::default()
        }
    }

    fn agent() -> Command {
        Command {
            program: PathBuf::from("/usr/local/bin/node"),
            args: vec!["/a/index.js".to_string()],
            env: vec![("PATH".to_string(), OsString::from("/usr/bin"))],
        }
    }

    fn script(folder: &Path, body: &str) -> PathBuf {
        let path = folder.join("fake-sandbox-exec");
        fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    #[test]
    fn wraps_the_command_in_sandbox_exec() {
        let folder = tempfile::tempdir().unwrap();
        let policy = policy(folder.path());
        let wrapped = Seatbelt::default().wrap(agent(), &policy).unwrap();
        assert_eq!(wrapped.program, PathBuf::from(SANDBOX_EXEC));
        let profile = policy.profile_file.to_str().unwrap().to_string();
        let tmp = format!("P0={}", folder.path().join("tmp").display());
        assert_eq!(
            wrapped.args,
            [
                "-f",
                &profile,
                "-D",
                &tmp,
                "--",
                "/usr/local/bin/node",
                "/a/index.js"
            ]
        );
        assert_eq!(
            wrapped.env,
            [
                ("PATH".to_string(), OsString::from("/usr/bin")),
                ("TMPDIR".to_string(), OsString::from("/private/var/t/tmp")),
            ]
        );
    }

    #[test]
    fn blocks_a_socket_at_its_real_path() {
        let folder = tempfile::tempdir().unwrap();
        let real = folder.path().canonicalize().unwrap();
        let tako_home = real.join("tako");
        fs::create_dir(&tako_home).unwrap();
        let link = real.join("link");
        symlink(&tako_home, &link).unwrap();
        let mut policy = policy(&real);
        policy.blocked_sockets = vec![link.join("takod.sock")];
        let wrapped = Seatbelt::default().wrap(agent(), &policy).unwrap();
        let blocked = format!("P1={}", tako_home.join("takod.sock").display());
        assert!(wrapped.args.contains(&blocked), "{:?}", wrapped.args);
    }

    #[test]
    fn a_socket_in_a_missing_folder_stops_the_bot() {
        let folder = tempfile::tempdir().unwrap();
        let mut policy = policy(folder.path());
        policy.blocked_sockets = vec![folder.path().join("missing/takod.sock")];
        let error = Seatbelt::default().wrap(agent(), &policy).unwrap_err();
        assert!(matches!(error, SandboxError::NoSocketFolder { .. }));
    }

    #[test]
    fn writes_the_profile_only_for_you() {
        let folder = tempfile::tempdir().unwrap();
        let policy = policy(folder.path());
        fs::write(&policy.profile_file, "old").unwrap();
        Seatbelt::default().wrap(agent(), &policy).unwrap();
        let written = fs::read_to_string(&policy.profile_file).unwrap();
        assert!(written.starts_with("(version 1)"));
        let mode = fs::metadata(&policy.profile_file)
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, PROFILE_MODE);
    }

    #[test]
    fn a_relative_program_is_refused() {
        let folder = tempfile::tempdir().unwrap();
        let mut command = agent();
        command.program = PathBuf::from("node");
        let error = Seatbelt::default()
            .wrap(command, &policy(folder.path()))
            .unwrap_err();
        assert!(matches!(error, SandboxError::BadPath(_)));
    }

    #[test]
    fn a_missing_sandbox_exec_is_missing() {
        let folder = tempfile::tempdir().unwrap();
        let seatbelt = Seatbelt::at(folder.path().join("sandbox-exec"));
        assert!(matches!(seatbelt.check(), SandboxState::Missing(_)));
    }

    #[test]
    fn a_failing_sandbox_exec_is_missing_with_its_exit() {
        let folder = tempfile::tempdir().unwrap();
        let seatbelt = Seatbelt::at(script(folder.path(), "exit 71")).with_check_limit(TEST_LIMIT);
        let SandboxState::Missing(reason) = seatbelt.check() else {
            panic!("expected Missing");
        };
        assert!(reason.contains("71"), "{reason}");
    }

    #[test]
    fn a_working_sandbox_exec_is_ready() {
        let folder = tempfile::tempdir().unwrap();
        let seatbelt = Seatbelt::at(script(folder.path(), "exit 0")).with_check_limit(TEST_LIMIT);
        assert_eq!(seatbelt.check(), SandboxState::Ready);
    }

    #[test]
    fn a_sandbox_exec_that_hangs_times_out() {
        let folder = tempfile::tempdir().unwrap();
        let seatbelt = Seatbelt::at(script(folder.path(), "exec sleep 30"));
        let SandboxState::Missing(reason) = seatbelt.check() else {
            panic!("expected Missing");
        };
        assert!(reason.contains("didn't finish"), "{reason}");
    }

    #[test]
    fn knows_its_own_start_failures() {
        let seatbelt = Seatbelt::default();
        assert!(seatbelt.failed_to_start("sandbox-exec: invalid data type of path filter"));
        assert!(seatbelt.failed_to_start(
            "node: warning\nsandbox-exec: sandbox_apply: Operation not permitted"
        ));
        assert!(!seatbelt.failed_to_start("Error: Cannot find module 'x'"));
        assert!(!seatbelt.failed_to_start("Error: no file sandbox-exec: x"));
    }
}
