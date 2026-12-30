use std::io;
use std::path::Path;

#[derive(Debug)]
pub struct Confined;

impl Confined {
    pub fn to(_: &Path, _: &Path) -> io::Result<Confined> {
        Ok(Confined)
    }

    pub fn every_process(&self) -> Vec<libc::pid_t> {
        Vec::new()
    }
}
