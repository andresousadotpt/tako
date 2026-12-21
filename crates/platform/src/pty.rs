use std::collections::BTreeMap;
use std::ffi::{CString, OsString};
use std::fs::{self, File};
use std::io;
use std::mem;
use std::os::fd::BorrowedFd;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};
use tako_protocol::terminal::{GridSize, TerminalExit};

#[cfg(target_os = "macos")]
#[path = "pty/macos.rs"]
mod system;
#[cfg(not(target_os = "macos"))]
#[path = "pty/other.rs"]
mod system;

const SHELL_VARIABLE: &str = "SHELL";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginShell {
    pub program: PathBuf,
    pub folder: PathBuf,
    pub env: BTreeMap<String, OsString>,
}

pub struct Pty {
    shell: libc::pid_t,
    master: Mutex<Box<dyn MasterPty + Send>>,
    child: Mutex<Box<dyn Child + Send + Sync>>,
}

impl Pty {
    pub fn open(size: GridSize, shell: &LoginShell) -> io::Result<Pty> {
        fs::read_dir(&shell.folder)?;
        require_executable(&shell.program)?;
        let mut command = CommandBuilder::new_default_prog();
        command.env_clear();
        for (name, value) in &shell.env {
            command.env(name, value);
        }
        command.env(SHELL_VARIABLE, &shell.program);
        command.cwd(&shell.folder);
        let pair = native_pty_system()
            .openpty(pty_size(size))
            .map_err(into_io)?;
        let child = pair.slave.spawn_command(command).map_err(into_io)?;
        let shell = child
            .process_id()
            .and_then(|process| libc::pid_t::try_from(process).ok())
            .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
        Ok(Pty {
            shell,
            master: Mutex::new(pair.master),
            child: Mutex::new(child),
        })
    }

    pub fn file(&self) -> io::Result<File> {
        let master = lock(&self.master);
        let descriptor = master
            .as_raw_fd()
            .ok_or_else(|| io::Error::from(io::ErrorKind::Unsupported))?;
        let copy = unsafe { BorrowedFd::borrow_raw(descriptor) }.try_clone_to_owned()?;
        Ok(File::from(copy))
    }

    pub fn resize(&self, size: GridSize) -> io::Result<()> {
        lock(&self.master).resize(pty_size(size)).map_err(into_io)
    }

    pub fn program_in_front(&self) -> Option<String> {
        let group = lock(&self.master).process_group_leader()?;
        if group == self.shell {
            None
        } else {
            system::name_of(group)
        }
    }

    pub fn wait_for_exit(&self) -> io::Result<TerminalExit> {
        self.exit_status(0)?
            .ok_or_else(|| io::Error::from(io::ErrorKind::WouldBlock))
    }

    pub fn has_exited(&self) -> bool {
        !matches!(self.exit_status(libc::WNOHANG), Ok(None))
    }

    pub fn has_processes(&self) -> bool {
        !self.has_exited() || !system::processes_of(self.shell).is_empty()
    }

    pub fn hang_up(&self) {
        let in_front = lock(&self.master).process_group_leader();
        for group in [Some(self.shell), in_front].into_iter().flatten() {
            unsafe { libc::killpg(group, libc::SIGHUP) };
        }
    }

    pub fn terminate(&self) {
        self.signal_every_process(libc::SIGTERM);
    }

    pub fn kill(&self) {
        self.signal_every_process(libc::SIGKILL);
    }

    fn signal_every_process(&self, signal: libc::c_int) {
        for process in system::processes_of(self.shell) {
            unsafe { libc::kill(process, signal) };
        }
        if !self.has_exited() {
            unsafe { libc::kill(self.shell, signal) };
        }
    }

    fn exit_status(&self, options: libc::c_int) -> io::Result<Option<TerminalExit>> {
        let mut info: libc::siginfo_t = unsafe { mem::zeroed() };
        loop {
            let code = unsafe {
                libc::waitid(
                    libc::P_PID,
                    self.shell as libc::id_t,
                    &raw mut info,
                    libc::WEXITED | libc::WNOWAIT | options,
                )
            };
            if code == 0 {
                return Ok(exit_of(&info));
            }
            let error = io::Error::last_os_error();
            if error.kind() != io::ErrorKind::Interrupted {
                return Err(error);
            }
        }
    }
}

impl Drop for Pty {
    fn drop(&mut self) {
        if self.has_exited() {
            let _ = lock(&self.child).wait();
        }
    }
}

fn require_executable(program: &Path) -> io::Result<()> {
    let path = CString::new(program.as_os_str().as_bytes())?;
    if unsafe { libc::access(path.as_ptr(), libc::X_OK) } == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

fn exit_of(info: &libc::siginfo_t) -> Option<TerminalExit> {
    if unsafe { info.si_pid() } == 0 {
        return None;
    }
    let status = unsafe { info.si_status() };
    Some(match info.si_code {
        libc::CLD_EXITED => TerminalExit::Code(status),
        _ => TerminalExit::Signal(status),
    })
}

fn pty_size(size: GridSize) -> PtySize {
    PtySize {
        rows: size.rows,
        cols: size.columns,
        pixel_width: size.columns.saturating_mul(size.cell_width),
        pixel_height: size.rows.saturating_mul(size.cell_height),
    }
}

fn into_io(error: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> io::Error {
    match error.into().downcast::<io::Error>() {
        Ok(error) => *error,
        Err(error) => io::Error::other(error),
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use std::io::{Read, Write};
    use std::os::unix::fs::PermissionsExt;
    use std::thread;
    use std::time::{Duration, Instant};

    use super::*;

    const WAIT: Duration = Duration::from_secs(5);
    const SIZE: GridSize = GridSize {
        columns: 80,
        rows: 24,
        cell_width: 8,
        cell_height: 16,
    };

    struct Script {
        folder: tempfile::TempDir,
        pty: Pty,
    }

    impl Drop for Script {
        fn drop(&mut self) {
            self.pty.kill();
        }
    }

    fn run(script: &str) -> Script {
        let folder = tempfile::tempdir().unwrap();
        let program = folder.path().join("shell");
        fs::write(&program, format!("#!/bin/sh\n{script}\n")).unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o700)).unwrap();
        let shell = LoginShell {
            program,
            folder: folder.path().to_path_buf(),
            env: BTreeMap::from([("GREETING".to_string(), "hello".into())]),
        };
        let pty = Pty::open(SIZE, &shell).unwrap();
        Script { folder, pty }
    }

    fn read_until(file: &mut File, expected: &str) -> String {
        let started = Instant::now();
        let mut text = String::new();
        while !text.contains(expected) {
            assert!(started.elapsed() < WAIT, "{expected:?} isn't in {text:?}");
            let mut bytes = [0; 1024];
            let length = file.read(&mut bytes).unwrap();
            assert!(length > 0, "{expected:?} isn't in {text:?}");
            text.push_str(&String::from_utf8_lossy(&bytes[..length]));
        }
        text
    }

    fn wait_until(is_done: impl Fn() -> bool) {
        let started = Instant::now();
        while !is_done() {
            assert!(started.elapsed() < WAIT);
            thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn a_shell_gets_only_its_environment_and_its_folder() {
        let script = run("env | sort | tr '\\n' ' '; pwd -P; echo end");
        let text = read_until(&mut script.pty.file().unwrap(), "end");
        let folder = fs::canonicalize(script.folder.path()).unwrap();
        assert!(text.contains("GREETING=hello"), "{text}");
        assert!(text.contains(folder.to_str().unwrap()), "{text}");
        assert!(!text.contains("CARGO"), "{text}");
    }

    #[test]
    fn a_shell_ends_with_its_code_or_its_signal() {
        let code = run("exit 3");
        assert_eq!(code.pty.wait_for_exit().unwrap(), TerminalExit::Code(3));
        assert!(code.pty.has_exited() && !code.pty.has_processes());
        let signal = run("kill -KILL $$");
        assert_eq!(signal.pty.wait_for_exit().unwrap(), TerminalExit::Signal(9));
    }

    #[test]
    fn a_resize_reaches_the_program() {
        let script = run("trap 'stty size' WINCH; echo ready; while :; do sleep 0.05; done");
        let mut output = script.pty.file().unwrap();
        read_until(&mut output, "ready");
        let wider = GridSize {
            columns: 132,
            rows: 40,
            ..SIZE
        };
        script.pty.resize(wider).unwrap();
        read_until(&mut output, "40 132");
    }

    #[test]
    fn the_program_in_front_has_a_name_and_the_shell_has_none() {
        let script = run("echo ready; read line; set -m; /bin/sleep 20");
        let mut file = script.pty.file().unwrap();
        read_until(&mut file, "ready");
        assert_eq!(script.pty.program_in_front(), None);
        file.write_all(b"\n").unwrap();
        wait_until(|| script.pty.program_in_front().as_deref() == Some("sleep"));
    }

    #[test]
    fn a_hang_up_ends_a_shell_and_the_program_in_front() {
        let script = run("set -m; echo ready; /bin/sleep 20");
        read_until(&mut script.pty.file().unwrap(), "ready");
        wait_until(|| script.pty.program_in_front().is_some());
        script.pty.hang_up();
        wait_until(|| !script.pty.has_processes());
    }

    #[test]
    fn a_kill_ends_a_program_that_ignores_the_other_signals_after_its_shell_is_gone() {
        let script = run("(trap '' HUP TERM; echo ready; while :; do sleep 0.1; done) & wait");
        read_until(&mut script.pty.file().unwrap(), "ready");
        script.pty.hang_up();
        wait_until(|| script.pty.has_exited());
        assert!(script.pty.has_processes());
        script.pty.terminate();
        thread::sleep(Duration::from_millis(200));
        assert!(script.pty.has_processes());
        script.pty.kill();
        wait_until(|| !script.pty.has_processes());
    }

    #[test]
    fn output_ends_when_the_shell_exits_and_leaves_a_program_behind() {
        let script = run("(trap '' HUP; sleep 2) & echo last; exit 0");
        let mut output = script.pty.file().unwrap();
        read_until(&mut output, "last");
        let started = Instant::now();
        while matches!(output.read(&mut [0; 1024]), Ok(length) if length > 0) {}
        assert!(started.elapsed() < Duration::from_secs(1));
        assert_eq!(script.pty.wait_for_exit().unwrap(), TerminalExit::Code(0));
    }

    #[test]
    fn a_shell_that_cant_start_is_an_error() {
        let folder = tempfile::tempdir().unwrap();
        let missing = folder.path().join("missing");
        let plain = folder.path().join("plain");
        fs::write(&plain, "exit 0\n").unwrap();
        let sh = PathBuf::from("/bin/sh");
        for (program, folder) in [
            (sh, missing.as_path()),
            (missing.clone(), folder.path()),
            (plain, folder.path()),
        ] {
            let shell = LoginShell {
                program,
                folder: folder.to_path_buf(),
                env: BTreeMap::new(),
            };
            assert!(Pty::open(SIZE, &shell).is_err(), "{shell:?}");
        }
    }
}
