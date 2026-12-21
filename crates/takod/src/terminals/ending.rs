use std::thread;
use std::time::{Duration, Instant};

use tako_platform::pty::Pty;

const GRACE: Duration = Duration::from_secs(2);
const POLL: Duration = Duration::from_millis(20);
const STEPS: [fn(&Pty); 3] = [Pty::hang_up, Pty::terminate, Pty::kill];

pub fn end_shell(pty: &Pty) {
    if pty.has_exited() {
        return;
    }
    for step in STEPS {
        step(pty);
        if is_gone_in_time(pty) {
            return;
        }
    }
    tracing::warn!("a terminal's program didn't end after SIGKILL");
}

fn is_gone_in_time(pty: &Pty) -> bool {
    let started = Instant::now();
    while pty.has_processes() {
        if started.elapsed() >= GRACE {
            return false;
        }
        thread::sleep(POLL);
    }
    true
}
