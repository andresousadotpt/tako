use std::io;

#[cfg(target_os = "macos")]
#[path = "running/macos.rs"]
mod system;
#[cfg(not(target_os = "macos"))]
#[path = "running/other.rs"]
mod system;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Running {
    pub started_micros: u64,
    pub parent: u32,
}

pub fn look_up(process: u32) -> io::Result<Option<Running>> {
    system::look_up(process)
}

pub fn every_id() -> Vec<libc::pid_t> {
    system::every_id()
}

#[cfg(target_os = "macos")]
pub fn is_yours(process: libc::pid_t) -> bool {
    system::is_yours(process)
}
