use std::fmt::Debug;
use std::process::{Command, Stdio};

use tako_protocol::storage::{FileVaultCheckResult, FileVaultState};

pub const FDESETUP: &str = "/usr/bin/fdesetup";

pub trait DiskEncryption: Debug + Send + Sync {
    fn filevault(&self) -> FileVaultState;
}

#[derive(Debug, Clone, Copy, Default)]
pub struct FdeSetup;

impl DiskEncryption for FdeSetup {
    fn filevault(&self) -> FileVaultState {
        let output = Command::new(FDESETUP)
            .arg("status")
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output();
        match output {
            Ok(output) if output.status.success() => {
                parse_status(&String::from_utf8_lossy(&output.stdout))
            }
            _ => FileVaultState::Unknown,
        }
    }
}

pub fn parse_status(stdout: &str) -> FileVaultState {
    let first_line = stdout.lines().next().unwrap_or_default().trim();
    if first_line.starts_with("FileVault is On") {
        FileVaultState::On
    } else if first_line.starts_with("FileVault is Off") {
        FileVaultState::Off
    } else {
        FileVaultState::Unknown
    }
}

pub fn check_result(state: FileVaultState, is_new_home: bool) -> FileVaultCheckResult {
    FileVaultCheckResult {
        state,
        warn: is_new_home && state == FileVaultState::Off,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_on_and_off() {
        assert_eq!(parse_status("FileVault is On.\n"), FileVaultState::On);
        assert_eq!(parse_status("FileVault is Off.\n"), FileVaultState::Off);
    }

    #[test]
    fn anything_else_is_unknown() {
        assert_eq!(parse_status(""), FileVaultState::Unknown);
        assert_eq!(
            parse_status("Error: Unknown volume or device specifier: '/'.\n"),
            FileVaultState::Unknown
        );
    }

    #[test]
    fn warns_only_on_first_run_with_filevault_off() {
        assert!(check_result(FileVaultState::Off, true).warn);
        assert!(!check_result(FileVaultState::Off, false).warn);
        assert!(!check_result(FileVaultState::On, true).warn);
        assert!(!check_result(FileVaultState::Unknown, true).warn);
    }
}
