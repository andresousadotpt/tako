use std::collections::VecDeque;
use std::io;
use std::path::Path;
use std::process::{ExitStatus, Stdio};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use agent_client_protocol::ByteStreams;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::watch;
use tokio::time::timeout;

use super::pipe::Pipe;
use crate::agents::start::StartPlan;
use crate::git::ignore_inherited_repo;

pub const STDERR_KEPT: usize = 64 * 1024;
pub const STDERR_LINES: usize = 20;
pub const STOP_GAP: Duration = Duration::from_secs(2);
const STOP_SIGNALS: [libc::c_int; 3] = [libc::SIGINT, libc::SIGTERM, libc::SIGKILL];

pub type AgentStreams = ByteStreams<Pipe<ChildStdin>, Pipe<ChildStdout>>;

#[derive(Debug, Default)]
struct StderrTail(VecDeque<u8>);

impl StderrTail {
    fn push(&mut self, bytes: &[u8]) {
        self.0.extend(bytes);
        let extra = self.0.len().saturating_sub(STDERR_KEPT);
        self.0.drain(..extra);
    }

    fn last_lines(&self, count: usize, known_values: &[String]) -> String {
        let bytes: Vec<u8> = self.0.iter().copied().collect();
        tako_redact::redact_last_lines(&String::from_utf8_lossy(&bytes), count, known_values)
    }
}

#[derive(Debug, Clone)]
pub struct AgentProcess {
    group: libc::pid_t,
    exit: watch::Receiver<Option<ExitStatus>>,
    stderr: Arc<Mutex<StderrTail>>,
}

pub struct Spawned {
    pub process: AgentProcess,
    pub streams: AgentStreams,
}

pub fn spawn(plan: &StartPlan, folder: &Path) -> io::Result<Spawned> {
    let mut child = command(plan, folder).spawn()?;
    let group = child
        .id()
        .and_then(|id| libc::pid_t::try_from(id).ok())
        .ok_or_else(|| io::Error::other("the agent exited at once"))?;
    let stdin = child.stdin.take().ok_or_else(|| missing("stdin"))?;
    let stdout = child.stdout.take().ok_or_else(|| missing("stdout"))?;
    let stderr = child.stderr.take().ok_or_else(|| missing("stderr"))?;
    let tail = Arc::new(Mutex::new(StderrTail::default()));
    tokio::spawn(keep_stderr(stderr, Arc::clone(&tail)));
    let (exited, exit) = watch::channel(None);
    tokio::spawn(wait_for_exit(child, exited));
    Ok(Spawned {
        process: AgentProcess {
            group,
            exit,
            stderr: tail,
        },
        streams: ByteStreams::new(Pipe(stdin), Pipe(stdout)),
    })
}

fn command(plan: &StartPlan, folder: &Path) -> Command {
    let mut command = Command::new(&plan.program);
    ignore_inherited_repo(command.as_std_mut());
    command
        .args(&plan.args)
        .envs(plan.env.iter().map(|(name, value)| (name, value)))
        .current_dir(folder)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0)
        .kill_on_drop(true);
    command
}

fn missing(stream: &str) -> io::Error {
    io::Error::other(format!("the agent has no {stream}"))
}

async fn keep_stderr(mut stderr: impl AsyncRead + Unpin, tail: Arc<Mutex<StderrTail>>) {
    let mut buffer = [0; 4096];
    while let Ok(read) = stderr.read(&mut buffer).await {
        if read == 0 {
            return;
        }
        lock(&tail).push(&buffer[..read]);
    }
}

async fn wait_for_exit(mut child: Child, exited: watch::Sender<Option<ExitStatus>>) {
    if let Ok(status) = child.wait().await {
        exited.send_replace(Some(status));
    }
}

impl AgentProcess {
    pub async fn exited(&self) {
        let mut exit = self.exit.clone();
        let _ = exit.wait_for(Option::is_some).await;
    }

    pub fn has_exited(&self) -> bool {
        self.exit.borrow().is_some()
    }

    pub fn last_stderr_lines(&self, known_values: &[String]) -> String {
        lock(&self.stderr).last_lines(STDERR_LINES, known_values)
    }

    pub async fn stop(&self) {
        if timeout(STOP_GAP, self.exited()).await.is_ok() {
            return;
        }
        for signal in STOP_SIGNALS {
            self.signal(signal);
            if timeout(STOP_GAP, self.exited()).await.is_ok() {
                return;
            }
        }
    }

    fn signal(&self, signal: libc::c_int) {
        if self.has_exited() {
            return;
        }
        unsafe {
            libc::killpg(self.group, signal);
        }
    }
}

fn lock(tail: &Mutex<StderrTail>) -> MutexGuard<'_, StderrTail> {
    tail.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::path::PathBuf;
    use std::time::Instant;

    use super::*;

    fn shell(script: &str) -> StartPlan {
        StartPlan {
            program: PathBuf::from("/bin/sh"),
            args: vec!["-c".to_string(), script.to_string()],
            env: vec![("PATH".to_string(), OsString::from("/usr/bin:/bin"))],
            meta: serde_json::Map::new(),
        }
    }

    #[test]
    fn keeps_only_the_last_bytes_of_stderr() {
        let mut tail = StderrTail::default();
        tail.push(&vec![b'a'; STDERR_KEPT]);
        tail.push(b"\nthe end\n");
        assert_eq!(tail.0.len(), STDERR_KEPT);
        assert_eq!(tail.last_lines(1, &[]), "the end");
    }

    #[test]
    fn returns_the_last_lines() {
        let mut tail = StderrTail::default();
        tail.push(b"one\ntwo\nthree\n");
        assert_eq!(tail.last_lines(2, &[]), "two\nthree");
    }

    #[test]
    fn an_agent_doesnt_inherit_a_git_repo() {
        let command = command(&shell("true"), Path::new("/"));
        let drops_git_dir = command
            .as_std()
            .get_envs()
            .any(|(name, value)| name == "GIT_DIR" && value.is_none());
        assert!(drops_git_dir);
    }

    #[tokio::test]
    async fn runs_in_the_folder_and_keeps_stderr() {
        let folder = tempfile::tempdir().unwrap();
        let spawned = spawn(&shell("pwd -P >&2"), folder.path()).unwrap();
        spawned.process.exited().await;
        tokio::time::sleep(Duration::from_millis(50)).await;
        let expected = folder.path().canonicalize().unwrap();
        assert_eq!(
            spawned.process.last_stderr_lines(&[]),
            expected.display().to_string()
        );
    }

    #[tokio::test]
    async fn runs_in_its_own_process_group() {
        let folder = tempfile::tempdir().unwrap();
        let spawned = spawn(&shell("sleep 30"), folder.path()).unwrap();
        let group = spawned.process.group;
        let (its_group, own_group) = unsafe { (libc::getpgid(group), libc::getpgid(0)) };
        assert_eq!(its_group, group);
        assert_ne!(its_group, own_group);
        drop(spawned.streams);
        spawned.process.stop().await;
    }

    #[tokio::test]
    async fn a_stop_ends_a_program_that_ignores_sigint() {
        let folder = tempfile::tempdir().unwrap();
        let spawned = spawn(&shell("trap '' INT; sleep 30"), folder.path()).unwrap();
        let started = Instant::now();
        spawned.process.stop().await;
        assert!(spawned.process.has_exited());
        assert!(started.elapsed() >= STOP_GAP * 2);
    }
}
