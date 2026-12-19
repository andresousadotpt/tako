use std::io::{self, Read};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc;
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
}

pub fn run_within(command: &mut Command, limit: Duration) -> Result<Finished, RunError> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(RunError::Start)?;
    let stdout = read_in_background(child.stdout.take());
    let stderr = read_in_background(child.stderr.take());
    let status = wait_within(&mut child, limit)?;
    Ok(Finished {
        status,
        stdout: stdout.recv_timeout(READ_AFTER_EXIT).unwrap_or_default(),
        stderr: stderr.recv_timeout(READ_AFTER_EXIT).unwrap_or_default(),
    })
}

fn wait_within(child: &mut Child, limit: Duration) -> Result<ExitStatus, RunError> {
    let deadline = Instant::now() + limit;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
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
    let _ = child.kill();
    let _ = child.wait();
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
    use super::*;

    #[test]
    fn returns_what_the_program_printed() {
        let mut echo = Command::new("/bin/sh");
        echo.args(["-c", "printf out; printf err >&2"]);
        let finished = run_within(&mut echo, Duration::from_secs(5)).unwrap();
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
}
