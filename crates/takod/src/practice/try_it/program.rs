use std::io;
use std::os::fd::OwnedFd;
use std::path::Path;
use std::pin::pin;
use std::process::Stdio;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use tako_platform::sandbox::Command;
use tokio::io::AsyncReadExt;
use tokio::net::unix::pipe::Receiver;
use tokio::process::Child;
use tokio::time::{Instant, interval, sleep_until, timeout};

use super::family::Family;
use super::output::Tail;
use super::stop::Stop;
use crate::acp::group::Group;
use crate::acp::inherited::keep_only_the_streams;
use crate::acp::leader::{Ended, LeaderWatch};

const LOOK_EVERY: Duration = Duration::from_millis(200);
const LAST_WORDS_WAIT: Duration = Duration::from_secs(1);
const EXIT_WAIT: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How {
    Passed,
    Failed,
    TooLong,
    Stopped,
}

pub struct Ran {
    pub how: How,
    pub took: Duration,
    pub output: Tail,
    pub is_gone: bool,
}

enum Until {
    ItEnded(Ended),
    TooLong,
    Stopped,
}

pub async fn run(
    command: &Command,
    folder: &Path,
    limit: Duration,
    stop: &mut Stop,
    started: impl FnOnce(u32, u64),
) -> io::Result<Ran> {
    let watch = LeaderWatch::new()?;
    let (output, mut child) = spawn(command, folder)?;
    let process = child
        .id()
        .ok_or_else(|| io::Error::other("the test exited at once"))?;
    let leader = libc::pid_t::try_from(process).map_err(io::Error::other)?;
    let group = Group::led_by(leader);
    let held = group.hold();
    let start = Instant::now();
    let mut family = Family::of(process);
    if let Some(at) = family.started(process) {
        started(process, at);
    }
    let tail = Arc::new(Mutex::new(Tail::default()));
    let mut reading = tokio::spawn(keep_the_end(output, Arc::clone(&tail)));
    let until = {
        let mut ended = pin!(watch.end_of(leader));
        let mut looks = interval(LOOK_EVERY);
        loop {
            tokio::select! {
                biased;
                ended = &mut ended => break Until::ItEnded(ended),
                () = stop.asked() => break Until::Stopped,
                () = sleep_until(start + limit) => break Until::TooLong,
                _ = looks.tick() => family.look(),
            }
        }
    };
    let took = start.elapsed();
    family.look();
    if !matches!(until, Until::ItEnded(Ended::Reaped)) {
        group.end_leftovers().await;
    }
    let status = timeout(EXIT_WAIT, child.wait()).await;
    let is_group_gone = status.is_ok() && !group.has_processes();
    drop(held);
    let is_family_gone = family.end().await;
    let how = match until {
        Until::TooLong => How::TooLong,
        Until::Stopped => How::Stopped,
        Until::ItEnded(_) => match status {
            Ok(Ok(status)) if status.success() => How::Passed,
            _ => How::Failed,
        },
    };
    if timeout(LAST_WORDS_WAIT, &mut reading).await.is_err() {
        reading.abort();
    }
    let output = std::mem::take(&mut *locked(&tail));
    Ok(Ran {
        how,
        took,
        output,
        is_gone: is_group_gone && is_family_gone,
    })
}

async fn keep_the_end(mut output: Receiver, tail: Arc<Mutex<Tail>>) {
    let mut buffer = [0; 4096];
    while let Ok(read) = output.read(&mut buffer).await {
        if read == 0 {
            return;
        }
        locked(&tail).push(&buffer[..read]);
    }
}

fn locked(tail: &Mutex<Tail>) -> MutexGuard<'_, Tail> {
    tail.lock().unwrap_or_else(PoisonError::into_inner)
}

fn spawn(command: &Command, folder: &Path) -> io::Result<(Receiver, Child)> {
    let (reader, writer) = io::pipe()?;
    let mut own = tokio::process::Command::new(&command.program);
    keep_only_the_streams(&mut own);
    own.args(&command.args)
        .env_clear()
        .envs(command.env.iter().map(|(name, value)| (name, value)))
        .current_dir(folder)
        .stdin(Stdio::null())
        .stdout(writer.try_clone()?)
        .stderr(writer)
        .process_group(0)
        .kill_on_drop(true);
    let child = own.spawn()?;
    Ok((Receiver::from_owned_fd(OwnedFd::from(reader))?, child))
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::path::PathBuf;

    use super::*;

    const LIMIT: Duration = Duration::from_secs(60);

    fn shell(script: &str) -> Command {
        Command {
            program: PathBuf::from("/bin/bash"),
            args: vec!["-c".to_string(), script.to_string()],
            env: vec![("PATH".to_string(), OsString::from("/usr/bin:/bin"))],
        }
    }

    async fn ran_within(script: &str, limit: Duration, mut stop: Stop) -> (Ran, tempfile::TempDir) {
        let folder = tempfile::tempdir().unwrap();
        let ran = run(&shell(script), folder.path(), limit, &mut stop, |_, _| {}).await;
        (ran.unwrap(), folder)
    }

    async fn ran(script: &str) -> (How, String) {
        let (ran, _) = ran_within(script, LIMIT, Stop::never()).await;
        assert!(ran.is_gone);
        (ran.how, ran.output.last_lines(&[]))
    }

    #[tokio::test]
    async fn a_test_passes_or_fails_with_its_last_words() {
        assert_eq!(ran("echo ok").await, (How::Passed, "ok".to_string()));
        let failed = ran("echo out; echo err >&2; exit 3").await;
        assert_eq!(failed, (How::Failed, "out\nerr".to_string()));
    }

    #[tokio::test]
    async fn a_test_gets_no_variable_of_takod_and_nothing_to_read() {
        let names = "compgen -e | grep -vxE '_|PWD|SHLVL|OLDPWD' | sort; read || echo nothing";
        assert_eq!(ran(names).await.1, "PATH\nnothing");
    }

    #[tokio::test]
    async fn a_test_that_hangs_ends_with_its_children_that_ignore_a_polite_signal() {
        let script = "trap '' TERM; (trap '' TERM; while true; do sleep 1; done) & echo $! > child; while true; do sleep 1; done";
        let (ran, folder) = ran_within(script, Duration::from_secs(1), Stop::never()).await;
        assert_eq!(ran.how, How::TooLong);
        assert!(ran.is_gone);
        assert!(is_over(&folder.path().join("child")));
    }

    #[tokio::test]
    async fn what_a_finished_test_left_running_ends_too() {
        let script = "(trap '' TERM; while true; do sleep 1; done) & echo $! > child; echo ok";
        let (ran, folder) = ran_within(script, LIMIT, Stop::never()).await;
        assert_eq!(ran.how, How::Passed);
        assert!(ran.is_gone);
        assert!(is_over(&folder.path().join("child")));
    }

    #[tokio::test]
    async fn a_stop_ends_a_test() {
        let (ran, _) = ran_within("sleep 60", LIMIT, Stop::asked_already()).await;
        assert_eq!(ran.how, How::Stopped);
        assert!(ran.is_gone);
    }

    #[tokio::test]
    async fn a_test_that_prints_without_end_is_cut() {
        let limit = Duration::from_secs(1);
        let (ran, _) = ran_within("yes", limit, Stop::never()).await;
        assert_eq!(ran.how, How::TooLong);
        assert!(ran.output.last_lines(&[]).ends_with("y\ny"));
    }

    #[tokio::test]
    async fn a_program_that_isnt_there_cant_start() {
        let mut missing = shell("true");
        missing.program = PathBuf::from("/nowhere/bash");
        let folder = Path::new("/");
        let mut stop = Stop::never();
        let ran = run(&missing, folder, LIMIT, &mut stop, |_, _| {}).await;
        assert!(ran.is_err());
    }

    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn a_child_that_left_the_group_ends_too() {
        let script = "/usr/bin/perl -e 'use POSIX; exit if fork; POSIX::setsid(); open(F, \">child\"); print F $$; close F; sleep 60' & while [ ! -s child ]; do sleep 0.1; done; sleep 1";
        let (ran, folder) = ran_within(script, LIMIT, Stop::never()).await;
        assert_eq!(ran.how, How::Passed);
        assert!(ran.is_gone);
        assert!(is_over(&folder.path().join("child")));
    }

    fn is_over(file: &Path) -> bool {
        let process = std::fs::read_to_string(file).unwrap();
        let process: libc::pid_t = process.trim().parse().unwrap();
        unsafe { libc::kill(process, 0) != 0 }
    }
}
