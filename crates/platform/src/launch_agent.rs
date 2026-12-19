use std::fmt;
use std::process::Command;

use objc2::rc::Retained;
use objc2_foundation::NSString;
use objc2_service_management::{SMAppService, SMAppServiceStatus};
use tako_protocol::{LaunchError, Launcher};

pub const LABEL: &str = "io.github.andresousadotpt.tako.takod";
pub const PLIST_NAME: &str = "io.github.andresousadotpt.tako.takod.plist";
pub const APP_BUNDLE_ID: &str = "io.github.andresousadotpt.tako";

const LAUNCHCTL: &str = "/bin/launchctl";
const OPEN: &str = "/usr/bin/open";
const NO_SUCH_SERVICE: i32 = 113;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentStatus {
    NotRegistered,
    Enabled,
    RequiresApproval,
    NotFound,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KickstartError {
    NotRegistered,
    Failed(String),
}

impl fmt::Display for KickstartError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            KickstartError::NotRegistered => {
                write!(formatter, "launchd has no service named {LABEL}")
            }
            KickstartError::Failed(reason) => write!(formatter, "launchctl failed: {reason}"),
        }
    }
}

impl std::error::Error for KickstartError {}

pub fn status() -> AgentStatus {
    let status = unsafe { agent().status() };
    status_from(status)
}

pub fn register() -> Result<(), String> {
    unsafe { agent().registerAndReturnError() }
        .map_err(|error| error.localizedDescription().to_string())
}

pub fn open_login_items() {
    unsafe { SMAppService::openSystemSettingsLoginItems() }
}

pub fn kickstart() -> Result<(), KickstartError> {
    let output = Command::new(LAUNCHCTL)
        .arg("kickstart")
        .arg(service_target(own_user_id()))
        .output()
        .map_err(|error| KickstartError::Failed(error.to_string()))?;
    kickstart_outcome(output.status.code(), &output.stderr)
}

pub fn open_app() -> Result<(), String> {
    let output = Command::new(OPEN)
        .arg("-b")
        .arg(APP_BUNDLE_ID)
        .output()
        .map_err(|error| error.to_string())?;
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
    }
}

pub struct Launchd;

impl Launcher for Launchd {
    fn start_takod(&self) -> Result<(), LaunchError> {
        kickstart().map_err(launch_error_from)
    }

    fn open_app(&self) -> Result<(), LaunchError> {
        open_app().map_err(LaunchError::Failed)
    }
}

fn launch_error_from(error: KickstartError) -> LaunchError {
    match error {
        KickstartError::NotRegistered => LaunchError::NotRegistered,
        KickstartError::Failed(reason) => LaunchError::Failed(reason),
    }
}

pub fn service_target(user_id: u32) -> String {
    format!("gui/{user_id}/{LABEL}")
}

fn kickstart_outcome(exit_code: Option<i32>, error_output: &[u8]) -> Result<(), KickstartError> {
    match exit_code {
        Some(0) => Ok(()),
        Some(NO_SUCH_SERVICE) => Err(KickstartError::NotRegistered),
        _ => Err(KickstartError::Failed(
            String::from_utf8_lossy(error_output).trim().to_string(),
        )),
    }
}

fn agent() -> Retained<SMAppService> {
    let plist_name = NSString::from_str(PLIST_NAME);
    unsafe { SMAppService::agentServiceWithPlistName(&plist_name) }
}

fn status_from(status: SMAppServiceStatus) -> AgentStatus {
    match status {
        SMAppServiceStatus::Enabled => AgentStatus::Enabled,
        SMAppServiceStatus::RequiresApproval => AgentStatus::RequiresApproval,
        SMAppServiceStatus::NotFound => AgentStatus::NotFound,
        _ => AgentStatus::NotRegistered,
    }
}

fn own_user_id() -> u32 {
    unsafe { libc::getuid() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_plist_name_is_the_label_with_plist_after_it() {
        assert_eq!(PLIST_NAME, format!("{LABEL}.plist"));
    }

    #[test]
    fn the_service_target_is_in_the_user_gui_domain() {
        assert_eq!(
            service_target(501),
            "gui/501/io.github.andresousadotpt.tako.takod"
        );
    }

    #[test]
    fn exit_code_113_means_takod_isnt_registered() {
        assert_eq!(
            kickstart_outcome(Some(113), b"Could not find service"),
            Err(KickstartError::NotRegistered)
        );
    }

    #[test]
    fn other_exit_codes_carry_the_error_output() {
        assert_eq!(kickstart_outcome(Some(0), b""), Ok(()));
        assert_eq!(
            kickstart_outcome(Some(5), b"Input/output error\n"),
            Err(KickstartError::Failed("Input/output error".to_string()))
        );
    }

    #[test]
    fn a_missing_service_means_launchd_must_open_the_app() {
        assert_eq!(
            launch_error_from(KickstartError::NotRegistered),
            LaunchError::NotRegistered
        );
    }

    #[test]
    fn each_service_status_maps_to_one_agent_status() {
        let cases = [
            (
                SMAppServiceStatus::NotRegistered,
                AgentStatus::NotRegistered,
            ),
            (SMAppServiceStatus::Enabled, AgentStatus::Enabled),
            (
                SMAppServiceStatus::RequiresApproval,
                AgentStatus::RequiresApproval,
            ),
            (SMAppServiceStatus::NotFound, AgentStatus::NotFound),
        ];
        for (status, expected) in cases {
            assert_eq!(status_from(status), expected);
        }
    }
}
