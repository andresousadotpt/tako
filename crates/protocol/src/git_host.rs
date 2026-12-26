use std::path::PathBuf;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::client::{CallError, Client};
use crate::error::RpcError;
use crate::storage::RepoId;
use crate::types::Empty;
use crate::{code, method};

pub const CHECK_TIMEOUT: Duration = Duration::from_secs(90);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HostType {
    Github,
    Gitlab,
    Other,
}

impl HostType {
    pub fn shown_name(self) -> Option<&'static str> {
        match self {
            HostType::Github => Some("GitHub"),
            HostType::Gitlab => Some("GitLab"),
            HostType::Other => None,
        }
    }

    pub fn cli(self) -> Option<&'static str> {
        match self {
            HostType::Github => Some("gh"),
            HostType::Gitlab => Some("glab"),
            HostType::Other => None,
        }
    }

    fn missing_cli_message(self) -> &'static str {
        match self {
            HostType::Github => {
                "tako needs gh to open pull requests on GitHub. Install it, then try again."
            }
            HostType::Gitlab => {
                "tako needs glab to open pull requests on GitLab. Install it, then try again."
            }
            HostType::Other => "tako can't open pull requests on this host.",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitHostCheckParams {
    pub folder: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitHostCheckResult {
    pub host: String,
    pub host_type: HostType,
    pub project: String,
    pub base_remote: String,
    pub remotes: Vec<String>,
    pub cli: String,
    pub account: Option<String>,
    pub token_in_plain_text: bool,
}

impl GitHostCheckResult {
    pub fn sign_in_command(&self) -> String {
        sign_in(&self.cli, &self.host)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitHostSetParams {
    pub folder: PathBuf,
    pub host_type: Option<HostType>,
    pub base_remote: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotReadyReason {
    NoRemote,
    UnknownHost,
    OtherHost,
    CliMissing,
    SignedOut,
    CliFailed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostNotReadyData {
    pub reason: NotReadyReason,
    pub repo: Option<RepoId>,
    pub host: Option<String>,
    pub host_type: Option<HostType>,
    pub base_remote: Option<String>,
    pub remotes: Vec<String>,
    pub output: Option<String>,
}

impl HostNotReadyData {
    pub fn check_command(&self) -> Option<String> {
        Some(format!("{} auth status", self.host_type?.cli()?))
    }

    pub fn sign_in_command(&self) -> Option<String> {
        let cli = self.host_type?.cli()?;
        Some(sign_in(cli, self.host.as_deref()?))
    }

    fn message(&self) -> String {
        let host = self.host.as_deref().unwrap_or("the git host");
        let host_type = self.host_type.unwrap_or(HostType::Other);
        let cli = host_type.cli().unwrap_or("The CLI");
        match self.reason {
            NotReadyReason::NoRemote => match &self.base_remote {
                Some(remote) => format!("The remote {remote} isn't on a git host."),
                None => "This folder has no git remote.".to_string(),
            },
            NotReadyReason::UnknownHost => format!("tako doesn't know what runs {host}."),
            NotReadyReason::OtherHost => format!("tako can't open pull requests on {host}."),
            NotReadyReason::CliMissing => host_type.missing_cli_message().to_string(),
            NotReadyReason::SignedOut => {
                format!(
                    "{cli} isn't signed in to {host}. Run `{}`.",
                    sign_in(cli, host)
                )
            }
            NotReadyReason::CliFailed => format!(
                "{cli} can't check your sign-in to {host}: {}",
                self.output.as_deref().unwrap_or("it gave no reason")
            ),
        }
    }
}

fn sign_in(cli: &str, host: &str) -> String {
    if matches!(host, "github.com" | "gitlab.com") {
        format!("{cli} auth login")
    } else {
        format!("{cli} auth login --hostname {host}")
    }
}

impl RpcError {
    pub fn host_not_ready(data: HostNotReadyData) -> RpcError {
        RpcError::new(code::HOST_NOT_READY, data.message()).with_data(data)
    }
}

impl Client {
    pub fn check_git_host(&self, folder: PathBuf) -> Result<GitHostCheckResult, CallError> {
        let params = GitHostCheckParams { folder };
        self.call_with_within(CHECK_TIMEOUT, method::GIT_HOST_CHECK, &params)
    }

    pub fn set_git_host(&self, params: &GitHostSetParams) -> Result<Empty, CallError> {
        self.call_with(method::GIT_HOST_SET, params)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(reason: NotReadyReason, host: &str, host_type: HostType) -> String {
        RpcError::host_not_ready(HostNotReadyData {
            reason,
            repo: None,
            host: Some(host.to_string()),
            host_type: Some(host_type),
            base_remote: Some("origin".to_string()),
            remotes: vec!["origin".to_string()],
            output: None,
        })
        .message
    }

    #[test]
    fn a_missing_cli_says_which_one_to_install() {
        assert_eq!(
            message(NotReadyReason::CliMissing, "github.com", HostType::Github),
            "tako needs gh to open pull requests on GitHub. Install it, then try again."
        );
    }

    #[test]
    fn signed_out_gives_the_command_for_that_host() {
        assert_eq!(
            message(NotReadyReason::SignedOut, "github.com", HostType::Github),
            "gh isn't signed in to github.com. Run `gh auth login`."
        );
        assert_eq!(
            message(
                NotReadyReason::SignedOut,
                "git.example.com",
                HostType::Gitlab
            ),
            "glab isn't signed in to git.example.com. Run `glab auth login --hostname git.example.com`."
        );
    }

    #[test]
    fn the_command_to_sign_in_needs_a_host_with_a_cli() {
        let signed_out = |host_type: HostType| HostNotReadyData {
            reason: NotReadyReason::SignedOut,
            repo: None,
            host: Some("github.com".to_string()),
            host_type: Some(host_type),
            base_remote: None,
            remotes: Vec::new(),
            output: None,
        };
        let command = signed_out(HostType::Github).sign_in_command();
        assert_eq!(command.as_deref(), Some("gh auth login"));
        assert_eq!(signed_out(HostType::Other).sign_in_command(), None);
    }
}
