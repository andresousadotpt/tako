use std::fmt::Debug;
use std::io;

pub trait SystemProtection: Debug + Send + Sync {
    fn is_on(&self) -> io::Result<bool>;
}

#[derive(Debug)]
pub struct SystemIntegrityProtection;

impl SystemProtection for SystemIntegrityProtection {
    #[cfg(target_os = "macos")]
    fn is_on(&self) -> io::Result<bool> {
        Ok(keeps_every_protection(macos::allowed_actions()?))
    }

    #[cfg(not(target_os = "macos"))]
    fn is_on(&self) -> io::Result<bool> {
        Err(io::Error::from(io::ErrorKind::Unsupported))
    }
}

#[cfg(target_os = "macos")]
fn keeps_every_protection(allowed_actions: u32) -> bool {
    allowed_actions & macos::ALLOWED_BY_CSRUTIL_DISABLE == 0
}

#[cfg(target_os = "macos")]
mod macos {
    use std::ffi::c_int;
    use std::io;

    const UNTRUSTED_KERNEL_EXTENSIONS: u32 = 1 << 0;
    const UNRESTRICTED_FILES: u32 = 1 << 1;
    const CONTROL_OF_OTHER_PROCESSES: u32 = 1 << 2;
    const KERNEL_DEBUGGER: u32 = 1 << 3;
    const APPLE_INTERNAL: u32 = 1 << 4;
    const UNRESTRICTED_DTRACE: u32 = 1 << 5;
    const UNRESTRICTED_NVRAM: u32 = 1 << 6;
    pub const ALLOWED_BY_CSRUTIL_DISABLE: u32 = UNTRUSTED_KERNEL_EXTENSIONS
        | UNRESTRICTED_FILES
        | CONTROL_OF_OTHER_PROCESSES
        | KERNEL_DEBUGGER
        | APPLE_INTERNAL
        | UNRESTRICTED_DTRACE
        | UNRESTRICTED_NVRAM;

    unsafe extern "C" {
        fn csr_get_active_config(config: *mut u32) -> c_int;
    }

    pub fn allowed_actions() -> io::Result<u32> {
        let mut config = 0;
        if unsafe { csr_get_active_config(&raw mut config) } == 0 {
            Ok(config)
        } else {
            Err(io::Error::last_os_error())
        }
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use std::process::Command;

    use super::macos::ALLOWED_BY_CSRUTIL_DISABLE;
    use super::*;

    const CONTROL_OF_OTHER_PROCESSES: u32 = 1 << 2;
    const UNAUTHENTICATED_ROOT: u32 = 1 << 11;

    #[test]
    fn one_missing_protection_counts_as_off() {
        for (allowed_actions, is_on) in [
            (0, true),
            (UNAUTHENTICATED_ROOT, true),
            (CONTROL_OF_OTHER_PROCESSES, false),
            (ALLOWED_BY_CSRUTIL_DISABLE, false),
        ] {
            assert_eq!(
                keeps_every_protection(allowed_actions),
                is_on,
                "{allowed_actions:#x}"
            );
        }
    }

    #[test]
    fn it_agrees_with_csrutil() {
        let output = Command::new("/usr/bin/csrutil")
            .arg("status")
            .output()
            .unwrap();
        let status = String::from_utf8(output.stdout).unwrap();
        let is_on = SystemIntegrityProtection.is_on().unwrap();
        assert_eq!(is_on, status.contains("status: enabled"), "{status}");
    }
}
