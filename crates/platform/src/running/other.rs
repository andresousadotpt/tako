use std::io;

use super::Running;

pub fn look_up(_: u32) -> io::Result<Option<Running>> {
    Err(io::Error::from(io::ErrorKind::Unsupported))
}

pub fn every_id() -> Vec<libc::pid_t> {
    Vec::new()
}
