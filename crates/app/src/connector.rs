use std::path::PathBuf;
use std::sync::Arc;

use tako_app::terminal::Channel;
use tako_platform::launch_agent::{self, AgentStatus};
use tako_protocol::terminal::GridSize;
use tako_protocol::types::{ClientKind, TerminalId};
use tako_protocol::{Client, Takod};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartError {
    NeedsApproval,
    Failed(String),
}

pub trait Connector: Send + Sync {
    fn connect(&self) -> Result<Arc<dyn Takod>, String>;
    fn start_takod(&self) -> Result<(), StartError>;
    fn attach_terminal(&self, terminal: &TerminalId, size: GridSize) -> Result<Channel, String>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartPolicy {
    Launchd,
    Never,
}

pub struct SocketConnector {
    socket: PathBuf,
    start_policy: StartPolicy,
}

impl SocketConnector {
    pub fn new(socket: PathBuf, start_policy: StartPolicy) -> SocketConnector {
        SocketConnector {
            socket,
            start_policy,
        }
    }
}

impl Connector for SocketConnector {
    fn connect(&self) -> Result<Arc<dyn Takod>, String> {
        let client = Client::connect(&self.socket).map_err(|error| error.to_string())?;
        Ok(Arc::new(client))
    }

    fn start_takod(&self) -> Result<(), StartError> {
        match self.start_policy {
            StartPolicy::Launchd => start_with_launchd(),
            StartPolicy::Never => Ok(()),
        }
    }

    fn attach_terminal(&self, terminal: &TerminalId, size: GridSize) -> Result<Channel, String> {
        let client = Client::connect(&self.socket).map_err(|error| error.to_string())?;
        client
            .hello(ClientKind::App)
            .map_err(|error| error.to_string())?;
        let channel = client
            .attach_terminal(terminal, size)
            .map_err(|error| error.to_string())?;
        Channel::try_from(channel).map_err(|error| error.to_string())
    }
}

pub fn start_policy(runs_from_bundle: bool, tako_home_is_set: bool) -> StartPolicy {
    if runs_from_bundle && !tako_home_is_set {
        StartPolicy::Launchd
    } else {
        StartPolicy::Never
    }
}

pub fn register_takod() -> Result<(), StartError> {
    match launch_agent::status() {
        AgentStatus::Enabled => Ok(()),
        AgentStatus::RequiresApproval => Err(StartError::NeedsApproval),
        AgentStatus::NotRegistered | AgentStatus::NotFound => {
            launch_agent::register().map_err(StartError::Failed)?;
            approval_check(launch_agent::status())
        }
    }
}

fn start_with_launchd() -> Result<(), StartError> {
    register_takod()?;
    launch_agent::kickstart().map_err(|error| StartError::Failed(error.to_string()))
}

fn approval_check(status: AgentStatus) -> Result<(), StartError> {
    match status {
        AgentStatus::RequiresApproval => Err(StartError::NeedsApproval),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_service_waiting_for_approval_needs_approval() {
        assert_eq!(
            approval_check(AgentStatus::RequiresApproval),
            Err(StartError::NeedsApproval)
        );
        assert_eq!(approval_check(AgentStatus::Enabled), Ok(()));
    }

    #[test]
    fn only_the_bundled_app_on_the_real_home_uses_launchd() {
        assert_eq!(start_policy(true, false), StartPolicy::Launchd);
        assert_eq!(start_policy(true, true), StartPolicy::Never);
        assert_eq!(start_policy(false, false), StartPolicy::Never);
    }

    #[test]
    fn the_bundled_plist_starts_takod_with_the_platform_label() {
        let plist_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("bundle/LaunchAgents")
            .join(launch_agent::PLIST_NAME);
        let plist = std::fs::read_to_string(plist_path).unwrap();
        let expected = [
            format!(
                "<key>Label</key>\n    <string>{}</string>",
                launch_agent::LABEL
            ),
            "<key>BundleProgram</key>\n    <string>Contents/MacOS/takod</string>".to_string(),
            "<key>ProcessType</key>\n    <string>Interactive</string>".to_string(),
            "<key>SuccessfulExit</key>\n        <false/>".to_string(),
        ];
        for line in expected {
            assert!(plist.contains(&line), "the plist lacks {line}");
        }
    }

    #[test]
    fn the_never_policy_starts_nothing() {
        let connector =
            SocketConnector::new(PathBuf::from("/nowhere/takod.sock"), StartPolicy::Never);
        assert_eq!(connector.start_takod(), Ok(()));
        assert!(connector.connect().is_err());
    }
}
