use std::collections::VecDeque;
use std::io;
use std::path::Path;
use std::process::Stdio;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use agent_client_protocol::ByteStreams;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::watch;
use tokio::task::JoinHandle;
use tokio::time::timeout;

use super::group::Group;
use super::inherited::keep_only_the_streams;
use super::leader::{Ended, LeaderWatch};
use super::pipe::Pipe;
use crate::agents::start::StartPlan;
use crate::git::ignore_inherited_repo;

pub const STDERR_KEPT: usize = 64 * 1024;
pub const STDERR_LINES: usize = 20;
pub const STOP_GAP: Duration = Duration::from_secs(2);
const GONE_WAIT: Duration = Duration::from_secs(6);
const LAST_STDERR_WAIT: Duration = Duration::from_secs(1);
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Phase {
    Runs,
    Exited,
    Gone,
}

#[derive(Debug, Clone)]
pub struct AgentProcess {
    group: Group,
    phase: watch::Receiver<Phase>,
    stderr: Arc<Mutex<StderrTail>>,
}

pub struct Spawned {
    pub process: AgentProcess,
    pub streams: AgentStreams,
}

pub struct Piped {
    pub process: AgentProcess,
    pub stdin: Pipe<ChildStdin>,
    pub stdout: Pipe<ChildStdout>,
}

pub fn spawn(plan: &StartPlan, folder: &Path) -> io::Result<Spawned> {
    let piped = spawn_piped(plan, folder)?;
    Ok(Spawned {
        process: piped.process,
        streams: ByteStreams::new(piped.stdin, piped.stdout),
    })
}

pub fn spawn_piped(plan: &StartPlan, folder: &Path) -> io::Result<Piped> {
    let watch = LeaderWatch::new()?;
    let mut child = command(plan, folder).spawn()?;
    let leader = child
        .id()
        .and_then(|id| libc::pid_t::try_from(id).ok())
        .ok_or_else(|| io::Error::other("the program exited at once"))?;
    let stdin = child.stdin.take().ok_or_else(|| missing("stdin"))?;
    let stdout = child.stdout.take().ok_or_else(|| missing("stdout"))?;
    let stderr = child.stderr.take().ok_or_else(|| missing("stderr"))?;
    let tail = Arc::new(Mutex::new(StderrTail::default()));
    let whole_stderr = tokio::spawn(keep_stderr(stderr, Arc::clone(&tail)));
    let group = Group::led_by(leader);
    let (reached, phase) = watch::channel(Phase::Runs);
    let ended = watch.end_of(leader);
    let held = group.clone();
    tokio::spawn(end_whole_group(child, ended, held, whole_stderr, reached));
    Ok(Piped {
        process: AgentProcess {
            group,
            phase,
            stderr: tail,
        },
        stdin: Pipe(stdin),
        stdout: Pipe(stdout),
    })
}

fn command(plan: &StartPlan, folder: &Path) -> Command {
    let mut command = Command::new(&plan.program);
    ignore_inherited_repo(command.as_std_mut());
    keep_only_the_streams(&mut command);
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
    io::Error::other(format!("the program has no {stream}"))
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

async fn end_whole_group(
    mut child: Child,
    ended: impl Future<Output = Ended>,
    group: Group,
    whole_stderr: JoinHandle<()>,
    reached: watch::Sender<Phase>,
) {
    let held = group.hold();
    let ended = ended.await;
    reached.send_replace(Phase::Exited);
    if ended == Ended::KeepsItsId {
        group.end_leftovers().await;
    }
    drop(held);
    let _ = child.wait().await;
    let _ = timeout(LAST_STDERR_WAIT, whole_stderr).await;
    reached.send_replace(Phase::Gone);
}

impl AgentProcess {
    pub async fn exited(&self) {
        self.reached(Phase::Exited).await;
    }

    pub async fn gone(&self) {
        self.reached(Phase::Gone).await;
    }

    pub fn has_exited(&self) -> bool {
        *self.phase.borrow() >= Phase::Exited
    }

    async fn reached(&self, wanted: Phase) {
        let mut phase = self.phase.clone();
        let _ = phase.wait_for(|phase| *phase >= wanted).await;
    }

    pub fn last_stderr_lines(&self, known_values: &[String]) -> String {
        lock(&self.stderr).last_lines(STDERR_LINES, known_values)
    }

    pub async fn stop(&self) {
        self.make_it_exit().await;
        let _ = timeout(GONE_WAIT, self.reached(Phase::Gone)).await;
    }

    async fn make_it_exit(&self) {
        if timeout(STOP_GAP, self.exited()).await.is_ok() {
            return;
        }
        for signal in STOP_SIGNALS {
            self.group.signal(signal);
            if timeout(STOP_GAP, self.exited()).await.is_ok() {
                return;
            }
        }
    }
}

fn lock(tail: &Mutex<StderrTail>) -> MutexGuard<'_, StderrTail> {
    tail.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::fs::File;
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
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
        spawned.process.stop().await;
        let expected = folder.path().canonicalize().unwrap();
        assert_eq!(
            spawned.process.last_stderr_lines(&[]),
            expected.display().to_string()
        );
    }

    #[tokio::test]
    async fn a_program_is_gone_only_after_its_last_words() {
        let folder = tempfile::tempdir().unwrap();
        let ends_before_its_last_words = "set -m; (sleep 0.3; echo 'The end.' >&2) & exit 3";
        let spawned = spawn(&shell(ends_before_its_last_words), folder.path()).unwrap();
        spawned.process.stop().await;
        assert_eq!(spawned.process.last_stderr_lines(&[]), "The end.");
    }

    #[tokio::test]
    async fn an_agent_gets_only_its_own_streams() {
        let folder = tempfile::tempdir().unwrap();
        let file = File::open("/dev/null").unwrap();
        let inheritable = unsafe { OwnedFd::from_raw_fd(libc::dup(file.as_raw_fd())) };
        let script = format!(
            "test -e /dev/fd/{} && echo open >&2 || echo closed >&2",
            inheritable.as_raw_fd()
        );
        let spawned = spawn(&shell(&script), folder.path()).unwrap();
        spawned.process.stop().await;
        assert_eq!(spawned.process.last_stderr_lines(&[]), "closed");
    }

    #[tokio::test]
    async fn runs_in_its_own_process_group() {
        let folder = tempfile::tempdir().unwrap();
        let spawned = spawn(&shell("sleep 30"), folder.path()).unwrap();
        let own_group = unsafe { libc::getpgid(0) };
        assert!(spawned.process.group.is_led_by_another_than(own_group));
        drop(spawned.streams);
        spawned.process.stop().await;
    }

    const LEAVES_A_SLEEPER: &str = "sleep 30 & echo $! >&2; exit 3";
    const LEAVES_A_STUBBORN_SLEEPER: &str =
        "(trap '' TERM; while :; do sleep 1; done) & echo $! >&2; sleep 0.3; exit 3";

    fn printed_pid(process: &AgentProcess) -> libc::pid_t {
        let stderr = process.last_stderr_lines(&[]);
        stderr.lines().last().unwrap().trim().parse().unwrap()
    }

    fn is_alive(pid: libc::pid_t) -> bool {
        unsafe { libc::kill(pid, 0) == 0 }
    }

    async fn leftover_after_a_stop(script: &str) -> libc::pid_t {
        let folder = tempfile::tempdir().unwrap();
        let spawned = spawn(&shell(script), folder.path()).unwrap();
        spawned.process.stop().await;
        printed_pid(&spawned.process)
    }

    #[tokio::test]
    async fn a_program_that_outlives_the_agent_is_stopped() {
        assert!(!is_alive(leftover_after_a_stop(LEAVES_A_SLEEPER).await));
    }

    #[tokio::test]
    async fn a_program_that_ignores_sigterm_is_stopped_too() {
        assert!(!is_alive(
            leftover_after_a_stop(LEAVES_A_STUBBORN_SLEEPER).await
        ));
    }

    #[tokio::test]
    async fn no_signal_goes_out_once_the_group_id_is_free() {
        let folder = tempfile::tempdir().unwrap();
        let spawned = spawn(&shell("exit 0"), folder.path()).unwrap();
        assert!(spawned.process.group.is_held());
        spawned.process.stop().await;
        assert!(!spawned.process.group.is_held());
        assert!(!spawned.process.group.signal(libc::SIGKILL));
    }

    #[tokio::test]
    async fn an_agent_that_leaves_nothing_is_gone_at_once() {
        let folder = tempfile::tempdir().unwrap();
        let spawned = spawn(&shell("exit 0"), folder.path()).unwrap();
        let started = Instant::now();
        spawned.process.stop().await;
        assert!(started.elapsed() < STOP_GAP);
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
