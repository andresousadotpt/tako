use std::io;

use tokio::signal::unix::{Signal, SignalKind, signal};

pub struct LeaderWatch {
    children: Signal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ended {
    KeepsItsId,
    Reaped,
}

impl LeaderWatch {
    pub fn new() -> io::Result<LeaderWatch> {
        Ok(LeaderWatch {
            children: signal(SignalKind::child())?,
        })
    }

    pub async fn end_of(mut self, leader: libc::pid_t) -> Ended {
        loop {
            if let Some(ended) = ended_without_reaping(leader) {
                return ended;
            }
            self.children.recv().await;
        }
    }
}

fn ended_without_reaping(leader: libc::pid_t) -> Option<Ended> {
    let id = libc::id_t::try_from(leader).ok()?;
    let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
    let options = libc::WEXITED | libc::WNOHANG | libc::WNOWAIT;
    let result = unsafe { libc::waitid(libc::P_PID, id, &raw mut info, options) };
    if result == -1 {
        return Some(Ended::Reaped);
    }
    (unsafe { info.si_pid() } == leader).then_some(Ended::KeepsItsId)
}
