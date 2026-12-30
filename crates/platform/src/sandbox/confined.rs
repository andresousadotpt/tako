use std::io;
use std::path::Path;

#[cfg(target_os = "macos")]
#[path = "confined/macos.rs"]
mod system;
#[cfg(not(target_os = "macos"))]
#[path = "confined/other.rs"]
mod system;

#[derive(Debug)]
pub struct Confined(system::Confined);

impl Confined {
    pub fn to(inside: &Path, around: &Path) -> io::Result<Confined> {
        system::Confined::to(inside, around).map(Confined)
    }

    pub fn every_process(&self) -> Vec<libc::pid_t> {
        self.0.every_process()
    }
}
