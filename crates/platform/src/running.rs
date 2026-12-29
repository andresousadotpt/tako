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

pub fn every_process() -> Vec<(u32, Running)> {
    let ids = every_id()
        .into_iter()
        .filter_map(|id| u32::try_from(id).ok());
    ids.filter_map(|id| Some((id, look_up(id).ok()??)))
        .collect()
}
