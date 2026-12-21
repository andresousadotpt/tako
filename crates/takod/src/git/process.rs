use std::io::{self, Read, Write};
use std::os::unix::process::CommandExt;
use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

const POLL: Duration = Duration::from_millis(2);
const TERM_WAIT: Duration = Duration::from_secs(2);

type Pipe = mpsc::Receiver<io::Result<Vec<u8>>>;

#[derive(Debug)]
pub struct Finished {
    pub status: ExitStatus,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

#[derive(Debug)]
pub enum RunError {
    Io(io::Error),
    TooSlow,
}

pub fn run_within(
    command: &mut Command,
    input: Option<Vec<u8>>,
    limit: Duration,
) -> Result<Finished, RunError> {
    let deadline = Instant::now() + limit;
    let stdin = if input.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    };
    let mut child = command
        .stdin(stdin)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0)
        .spawn()
        .map_err(RunError::Io)?;
    write_in_background(child.stdin.take(), input);
    let stdout = read_in_background(child.stdout.take());
    let stderr = read_in_background(child.stderr.take());
    let finished = finish(&mut child, &stdout, &stderr, deadline);
    if finished.is_err() {
        stop_group(&mut child);
    }
    finished
}

fn finish(
    child: &mut Child,
    stdout: &Pipe,
    stderr: &Pipe,
    deadline: Instant,
) -> Result<Finished, RunError> {
    let status = exit_before(child, deadline)
        .map_err(RunError::Io)?
        .ok_or(RunError::TooSlow)?;
    Ok(Finished {
        status,
        stdout: bytes_before(stdout, deadline)?,
        stderr: bytes_before(stderr, deadline)?,
    })
}

fn exit_before(child: &mut Child, deadline: Instant) -> io::Result<Option<ExitStatus>> {
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Some(status));
        }
        if Instant::now() >= deadline {
            return Ok(None);
        }
        thread::sleep(POLL);
    }
}

fn bytes_before(pipe: &Pipe, deadline: Instant) -> Result<Vec<u8>, RunError> {
    let left = deadline.saturating_duration_since(Instant::now());
    match pipe.recv_timeout(left) {
        Ok(read) => read.map_err(RunError::Io),
        Err(RecvTimeoutError::Timeout) => Err(RunError::TooSlow),
        Err(RecvTimeoutError::Disconnected) => Err(RunError::Io(io::Error::other("no output"))),
    }
}

fn write_in_background(pipe: Option<ChildStdin>, input: Option<Vec<u8>>) {
    if let Some((mut pipe, input)) = pipe.zip(input) {
        thread::spawn(move || {
            let _ = pipe.write_all(&input);
        });
    }
}

fn read_in_background(pipe: Option<impl Read + Send + 'static>) -> Pipe {
    let (sender, receiver) = mpsc::channel();
    if let Some(mut pipe) = pipe {
        thread::spawn(move || {
            let mut bytes = Vec::new();
            let read = pipe.read_to_end(&mut bytes).map(|_| bytes);
            let _ = sender.send(read);
        });
    }
    receiver
}

fn stop_group(child: &mut Child) {
    signal_group(child, libc::SIGTERM);
    if !matches!(exit_before(child, Instant::now() + TERM_WAIT), Ok(Some(_))) {
        signal_group(child, libc::SIGKILL);
        let _ = child.wait();
    }
}

fn signal_group(child: &Child, signal: libc::c_int) {
    if let Ok(group) = libc::pid_t::try_from(child.id()) {
        unsafe {
            libc::killpg(group, signal);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use super::*;

    const TEST_LIMIT: Duration = Duration::from_secs(60);

    fn shell(script: &str) -> Command {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", script]);
        command
    }

    #[test]
    fn returns_the_bytes_it_printed() {
        let finished = run_within(
            &mut shell("printf 'a\\0b'; printf err >&2"),
            None,
            TEST_LIMIT,
        )
        .unwrap();
        assert!(finished.status.success());
        assert_eq!(finished.stdout, b"a\0b");
        assert_eq!(finished.stderr, b"err");
    }

    #[test]
    fn reads_more_than_a_pipe_holds() {
        let script = "head -c 1000000 /dev/zero";
        let finished = run_within(&mut shell(script), None, TEST_LIMIT).unwrap();
        assert_eq!(finished.stdout.len(), 1_000_000);
    }

    #[test]
    fn writes_more_input_than_a_pipe_holds() {
        let input = vec![b'a'; 1_000_000];
        let finished = run_within(&mut shell("cat"), Some(input.clone()), TEST_LIMIT).unwrap();
        assert_eq!(finished.stdout, input);
    }

    #[test]
    fn stops_the_whole_process_group_at_the_limit() {
        let folder = tempfile::tempdir().unwrap();
        let pid_file = folder.path().join("pid");
        let script = format!("sleep 30 & echo $! > '{}'; wait", pid_file.display());
        let started = Instant::now();
        let result = run_within(&mut shell(&script), None, Duration::from_millis(500));
        assert!(matches!(result, Err(RunError::TooSlow)));
        assert!(started.elapsed() < Duration::from_secs(10));
        assert!(ends_soon(&pid_file));
    }

    fn ends_soon(pid_file: &Path) -> bool {
        let pid: libc::pid_t = fs::read_to_string(pid_file)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            let is_gone = unsafe { libc::kill(pid, 0) } != 0;
            if is_gone {
                return true;
            }
            thread::sleep(POLL);
        }
        false
    }

    #[test]
    fn a_missing_program_fails_to_start() {
        let result = run_within(&mut Command::new("/no/such/program"), None, TEST_LIMIT);
        assert!(matches!(result, Err(RunError::Io(_))));
    }
}
