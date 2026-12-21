use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::ptr;

use core_foundation::base::TCFType;
use core_foundation::string::CFString;
use core_foundation_sys::base::CFRelease;
use core_foundation_sys::locale::{CFLocaleCopyCurrent, CFLocaleGetIdentifier};

const LAUNCHCTL: &str = "/bin/launchctl";
const SSH_AGENT_VARIABLE: &str = "SSH_AUTH_SOCK";
const LOCALES: &str = "/usr/share/locale";
const FALLBACK_LOCALE: &str = "en_US.UTF-8";

pub fn temp_folder() -> Option<PathBuf> {
    let key = libc::_CS_DARWIN_USER_TEMP_DIR;
    let length = unsafe { libc::confstr(key, ptr::null_mut(), 0) };
    let mut path = vec![0_u8; length];
    let written = unsafe { libc::confstr(key, path.as_mut_ptr().cast(), path.len()) };
    if written == 0 || written != length {
        return None;
    }
    path.truncate(written - 1);
    Some(PathBuf::from(OsString::from_vec(path)))
}

pub fn ssh_agent() -> Option<PathBuf> {
    let output = Command::new(LAUNCHCTL)
        .args(["getenv", SSH_AGENT_VARIABLE])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let path = output.stdout.trim_ascii_end().to_vec();
    (!path.is_empty()).then(|| PathBuf::from(OsString::from_vec(path)))
}

pub fn locale() -> String {
    let locale = posix_locale(&your_locale());
    if Path::new(LOCALES).join(&locale).is_dir() {
        locale
    } else {
        FALLBACK_LOCALE.to_string()
    }
}

fn your_locale() -> String {
    unsafe {
        let locale = CFLocaleCopyCurrent();
        let identifier = CFString::wrap_under_get_rule(CFLocaleGetIdentifier(locale)).to_string();
        CFRelease(locale.cast());
        identifier
    }
}

fn posix_locale(identifier: &str) -> String {
    let (name, _) = identifier.split_once('@').unwrap_or((identifier, ""));
    let mut parts = name.split(['_', '-']);
    let language = parts.next().unwrap_or_default();
    match parts.next_back() {
        Some(region) => format!("{language}_{region}.UTF-8"),
        None => format!("{language}.UTF-8"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mac_locale_becomes_a_posix_one() {
        for (identifier, expected) in [
            ("en_US", "en_US.UTF-8"),
            ("zh-Hans_CN", "zh_CN.UTF-8"),
            ("pt_PT@currency=USD", "pt_PT.UTF-8"),
            ("en", "en.UTF-8"),
        ] {
            assert_eq!(posix_locale(identifier), expected);
        }
    }

    #[test]
    fn the_temp_folder_is_a_folder() {
        assert!(temp_folder().unwrap().is_dir());
    }
}
