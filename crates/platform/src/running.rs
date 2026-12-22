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
