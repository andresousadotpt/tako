use std::ffi::{CStr, OsStr, c_char};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;
use std::ptr;

#[cfg(target_os = "macos")]
#[path = "account/macos.rs"]
mod system;
#[cfg(not(target_os = "macos"))]
#[path = "account/other.rs"]
mod system;

const RECORD_BYTES: usize = 16 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    pub name: String,
    pub home: PathBuf,
    pub shell: PathBuf,
    pub temp_folder: Option<PathBuf>,
    pub ssh_agent: Option<PathBuf>,
    pub locale: String,
}

impl Account {
    pub fn own() -> io::Result<Account> {
        let mut buffer = vec![0; RECORD_BYTES];
        let record = own_record(&mut buffer)?;
        Ok(Account {
            name: text(record.pw_name)?.to_string_lossy().into_owned(),
            home: PathBuf::from(text(record.pw_dir)?),
            shell: PathBuf::from(text(record.pw_shell)?),
            temp_folder: system::temp_folder(),
            ssh_agent: system::ssh_agent(),
            locale: locale(),
        })
    }
}

pub fn locale() -> String {
    system::locale()
}

fn own_record(buffer: &mut [c_char]) -> io::Result<libc::passwd> {
    let mut record: libc::passwd = unsafe { std::mem::zeroed() };
    let mut found = ptr::null_mut();
    let code = unsafe {
        libc::getpwuid_r(
            libc::getuid(),
            &raw mut record,
            buffer.as_mut_ptr(),
            buffer.len(),
            &raw mut found,
        )
    };
    match code {
        0 if found.is_null() => Err(io::Error::from(io::ErrorKind::NotFound)),
        0 => Ok(record),
        code => Err(io::Error::from_raw_os_error(code)),
    }
}

fn text<'a>(field: *const c_char) -> io::Result<&'a OsStr> {
    if field.is_null() {
        return Err(io::Error::from(io::ErrorKind::InvalidData));
    }
    let bytes = unsafe { CStr::from_ptr(field) }.to_bytes();
    Ok(OsStr::from_bytes(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn your_account_has_a_name_a_home_and_a_shell() {
        let account = Account::own().unwrap();
        assert!(!account.name.is_empty());
        assert!(account.home.is_absolute() && account.shell.is_absolute());
        assert!(account.locale.ends_with(".UTF-8"));
    }
}
