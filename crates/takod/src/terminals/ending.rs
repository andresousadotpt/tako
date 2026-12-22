use std::thread;
use std::time::{Duration, Instant};

use tako_platform::pty::{ProcessSession, Pty};

const GRACE: Duration = Duration::from_secs(2);
const POLL: Duration = Duration::from_millis(20);

pub type EndProcesses = fn(&Pty);

pub fn end_shell(pty: &Pty) {
    if !pty.has_exited() {
        end_cli(pty);
    }
}

pub fn end_cli(pty: &Pty) {
    let is_gone = || !pty.has_processes();
    if is_gone() {
        return;
    }
    pty.hang_up();
    if is_true_in_time(is_gone) {
        return;
    }
    pty.terminate();
    if is_true_in_time(is_gone) {
        return;
    }
    warn_unless(is_true_in_time(|| {
        pty.kill();
        is_gone()
    }));
}

pub fn end_every_process_of(session: ProcessSession) {
    if session.is_empty() {
        return;
    }
    session.terminate();
    if is_true_in_time(|| session.is_empty()) {
        return;
    }
    warn_unless(is_true_in_time(|| {
        session.kill();
        session.is_empty()
    }));
}

fn is_true_in_time(is_true: impl Fn() -> bool) -> bool {
    let started = Instant::now();
    while !is_true() {
        if started.elapsed() >= GRACE {
            return false;
        }
        thread::sleep(POLL);
    }
    true
}

fn warn_unless(ended: bool) {
    if !ended {
        tracing::warn!("a terminal's program didn't end after SIGKILL");
    }
}
