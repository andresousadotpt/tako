use std::process::{Command, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const POLL: Duration = Duration::from_millis(10);

pub fn status_within(command: &mut Command, limit: Duration) -> ExitStatus {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("can't start the program");
    let deadline = Instant::now() + limit;
    loop {
        if let Some(status) = child.try_wait().expect("can't wait for the program") {
            return status;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("the program still ran after {limit:?}, so the test stopped it");
        }
        thread::sleep(POLL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_LIMIT: Duration = Duration::from_secs(60);

    #[test]
    fn returns_the_status_of_a_program_that_ends() {
        let status = status_within(&mut Command::new("/usr/bin/true"), TEST_LIMIT);
        assert!(status.success());
    }

    #[test]
    #[should_panic(expected = "still ran")]
    fn stops_a_program_that_runs_too_long() {
        let mut sleep = Command::new("/bin/sleep");
        sleep.arg("5");
        status_within(&mut sleep, Duration::from_millis(50));
    }
}
