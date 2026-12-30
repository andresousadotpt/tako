use std::ffi::{CStr, CString, c_char, c_int};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::{io, mem, ptr};

use crate::running::{every_id, is_yours};

const SANDBOX_CHECK: &CStr = c"sandbox_check";
const WRITE: &CStr = c"file-write-data";
const NO_FILTER: c_int = 0;
const PATH_FILTER: c_int = 1;
const NO_REPORT: c_int = 0x4000_0000;
const ALLOWED: c_int = 0;
const DENIED: c_int = 1;

type SandboxCheck = unsafe extern "C" fn(libc::pid_t, *const c_char, c_int, ...) -> c_int;

#[derive(Debug)]
pub struct Confined {
    sandbox_check: SandboxCheck,
    inside: CString,
    around: CString,
}

impl Confined {
    pub fn to(inside: &Path, around: &Path) -> io::Result<Confined> {
        let confined = Confined {
            sandbox_check: sandbox_check()?,
            inside: real(inside)?,
            around: real(around)?,
        };
        if confined.knows_that_takod_is_free() {
            Ok(confined)
        } else {
            Err(io::Error::other(
                "macOS doesn't say what a process in a sandbox may write",
            ))
        }
    }

    pub fn every_process(&self) -> Vec<libc::pid_t> {
        if !self.knows_that_takod_is_free() {
            return Vec::new();
        }
        let yours = every_id().into_iter().filter(|process| is_yours(*process));
        yours.filter(|process| self.holds(*process)).collect()
    }

    fn holds(&self, process: libc::pid_t) -> bool {
        self.is_in_a_sandbox(process)
            && self.may_write(process, &self.inside) == ALLOWED
            && self.may_write(process, &self.around) == DENIED
    }

    fn knows_that_takod_is_free(&self) -> bool {
        let takod = unsafe { libc::getpid() };
        [&self.inside, &self.around]
            .iter()
            .all(|folder| self.may_write(takod, folder) == ALLOWED)
    }

    fn is_in_a_sandbox(&self, process: libc::pid_t) -> bool {
        unsafe { (self.sandbox_check)(process, ptr::null(), NO_FILTER) == DENIED }
    }

    fn may_write(&self, process: libc::pid_t, folder: &CStr) -> c_int {
        let filter = PATH_FILTER | NO_REPORT;
        unsafe { (self.sandbox_check)(process, WRITE.as_ptr(), filter, folder.as_ptr()) }
    }
}

fn sandbox_check() -> io::Result<SandboxCheck> {
    let found = unsafe { libc::dlsym(libc::RTLD_DEFAULT, SANDBOX_CHECK.as_ptr()) };
    if found.is_null() {
        return Err(io::Error::other("this macOS has no sandbox_check"));
    }
    Ok(unsafe { mem::transmute::<*mut libc::c_void, SandboxCheck>(found) })
}

fn real(folder: &Path) -> io::Result<CString> {
    let folder = folder.canonicalize()?;
    CString::new(folder.as_os_str().as_bytes()).map_err(io::Error::other)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::process::Command;

    use super::*;

    #[test]
    fn a_process_with_no_sandbox_is_never_found() {
        let root = tempfile::tempdir().unwrap();
        let copy = root.path().join("copy");
        fs::create_dir(&copy).unwrap();
        let confined = Confined::to(&copy, root.path()).unwrap();
        let mut child = Command::new("/bin/sleep").arg("30").spawn().unwrap();
        assert!(is_yours(child.id().cast_signed()));
        assert!(confined.every_process().is_empty());
        child.kill().unwrap();
        child.wait().unwrap();
    }

    #[test]
    fn a_folder_that_is_gone_finds_nothing() {
        let root = tempfile::tempdir().unwrap();
        let copy = root.path().join("copy");
        assert!(Confined::to(&copy, root.path()).is_err());
        fs::create_dir(&copy).unwrap();
        let confined = Confined::to(&copy, root.path()).unwrap();
        drop(root);
        assert!(!confined.knows_that_takod_is_free());
        assert!(confined.every_process().is_empty());
    }
}
