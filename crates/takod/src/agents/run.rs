use std::io::{self, Read};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant};

const POLL: Duration = Duration::from_millis(10);
const READ_AFTER_EXIT: Duration = Duration::from_millis(200);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finished {
    pub status: ExitStatus,
    pub stdout: String,
    pub stderr: String,
}

#[derive(Debug)]
pub enum RunError {
    Start(io::Error),
    TooSlow(Duration),
    Stopped,
}

#[derive(Debug, Clone, Default)]
pub struct StopSwitch(Arc<AtomicBool>);

impl StopSwitch {
    pub fn stop(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn is_stopped(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

pub fn run_within(command: &mut Command, limit: Duration) -> Result<Finished, RunError> {
    run_until_stopped(command, limit, &StopSwitch::default())
}

pub fn run_until_stopped(
    command: &mut Command,
    limit: Duration,
    switch: &StopSwitch,
) -> Result<Finished, RunError> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(RunError::Start)?;
    let deadline = Instant::now() + limit;
    let stdout = read_in_background(child.stdout.take());
    let stderr = read_in_background(child.stderr.take());
    let status = wait_until(&mut child, deadline, limit, switch)?;
    Ok(Finished {
        status,
        stdout: printed_by(&stdout, deadline),
        stderr: printed_by(&stderr, deadline),
    })
}

pub fn wait_within(child: &mut Child, limit: Duration) -> Result<ExitStatus, RunError> {
    let deadline = Instant::now() + limit;
    wait_until(child, deadline, limit, &StopSwitch::default())
}

fn printed_by(output: &mpsc::Receiver<String>, deadline: Instant) -> String {
    let left = deadline.saturating_duration_since(Instant::now());
    output
        .recv_timeout(left.max(READ_AFTER_EXIT))
        .unwrap_or_default()
}

fn wait_until(
    child: &mut Child,
    deadline: Instant,
    limit: Duration,
    switch: &StopSwitch,
) -> Result<ExitStatus, RunError> {
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) if switch.is_stopped() => {
                stop(child);
                return Err(RunError::Stopped);
            }
            Ok(None) if Instant::now() < deadline => thread::sleep(POLL),
            Ok(None) => {
                stop(child);
                return Err(RunError::TooSlow(limit));
            }
            Err(error) => {
                stop(child);
                return Err(RunError::Start(error));
            }
        }
    }
}

fn stop(child: &mut Child) {
    stop_the_group_it_leads(child);
    let _ = child.kill();
    let _ = child.wait();
}

fn stop_the_group_it_leads(child: &Child) {
    unsafe { libc::killpg(child.id().cast_signed(), libc::SIGKILL) };
}

fn read_in_background(pipe: Option<impl Read + Send + 'static>) -> mpsc::Receiver<String> {
    let (sender, receiver) = mpsc::channel();
    if let Some(mut pipe) = pipe {
        thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = pipe.read_to_end(&mut bytes);
            let _ = sender.send(String::from_utf8_lossy(&bytes).into_owned());
        });
    }
    receiver
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::process::CommandExt;

    use super::*;

    const TEST_LIMIT: Duration = Duration::from_secs(60);

    fn is_running(process: libc::pid_t) -> bool {
        unsafe { libc::kill(process, 0) == 0 }
    }

    #[test]
    fn a_stopped_program_takes_its_group_along() {
        let folder = tempfile::tempdir().unwrap();
        let started = folder.path().join("started");
        let mut shell = Command::new("/bin/sh");
        shell
            .current_dir(folder.path())
            .args(["-c", "/bin/sleep 60 & echo $! > new; mv new started; wait"])
            .process_group(0);
        let switch = StopSwitch::default();
        let presser = switch.clone();
        let seen = started.clone();
        thread::spawn(move || {
            while !seen.exists() {
                thread::sleep(POLL);
            }
            presser.stop();
        });
        let stopped = run_until_stopped(&mut shell, TEST_LIMIT, &switch);
        assert!(matches!(stopped, Err(RunError::Stopped)));
        let sleeper = fs::read_to_string(started).unwrap().trim().parse().unwrap();
        let deadline = Instant::now() + TEST_LIMIT;
        while is_running(sleeper) && Instant::now() < deadline {
            thread::sleep(POLL);
        }
        assert!(!is_running(sleeper));
    }

    #[test]
    fn returns_what_the_program_printed() {
        let mut echo = Command::new("/bin/sh");
        echo.args(["-c", "printf out; printf err >&2"]);
        let finished = run_within(&mut echo, TEST_LIMIT).unwrap();
        assert!(finished.status.success());
        assert_eq!(finished.stdout, "out");
        assert_eq!(finished.stderr, "err");
    }

    #[test]
    fn stops_a_program_that_runs_too_long() {
        let mut sleep = Command::new("/bin/sleep");
        sleep.arg("5");
        let started = Instant::now();
        let result = run_within(&mut sleep, Duration::from_millis(50));
        assert!(matches!(result, Err(RunError::TooSlow(_))));
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn a_missing_program_fails_to_start() {
        let result = run_within(
            &mut Command::new("/no/such/program"),
            Duration::from_secs(1),
        );
        assert!(matches!(result, Err(RunError::Start(_))));
    }

    #[test]
    fn a_pressed_switch_stops_the_program() {
        let switch = StopSwitch::default();
        let presser = switch.clone();
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(50));
            presser.stop();
        });
        let started = Instant::now();
        let mut command = Command::new("sleep");
        let stopped = run_until_stopped(command.arg("20"), Duration::from_secs(20), &switch);
        assert!(matches!(stopped, Err(RunError::Stopped)));
        assert!(started.elapsed() < Duration::from_secs(10));
    }
}
