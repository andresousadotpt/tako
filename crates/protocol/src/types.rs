use std::fmt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::arm::ArmId;
use crate::model::ModelSetting;
use crate::pull_request::PullRequestEnd;
use crate::storage::RepoId;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClientKind {
    App,
    Cli,
    Notifier,
    Test,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HelloParams {
    pub protocol: u32,
    pub client: ClientKind,
    pub version: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HelloResult {
    pub protocol: u32,
    pub version: String,
    pub pid: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Empty {}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SessionId(pub String);

impl fmt::Display for SessionId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TerminalId(pub String);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunningTerminal {
    pub terminal: TerminalId,
    pub session: SessionId,
    #[serde(default)]
    pub folder: Option<PathBuf>,
    #[serde(default)]
    pub repo: Option<RepoId>,
    #[serde(default)]
    pub cli: Option<RunningCli>,
    pub title: String,
    #[serde(default)]
    pub session_title: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunningCli {
    pub arm: ArmId,
    pub agent_name: String,
    pub repo: RepoId,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Status {
    pub sessions: u32,
    pub arms: u32,
    pub bots: u32,
    pub shells: u32,
    pub terminals: Vec<RunningTerminal>,
    pub draining: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StopReason {
    StopAll,
    Idle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stopping {
    pub reason: StopReason,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StopAllResult {
    pub arms: u32,
    pub bots: u32,
    pub shells: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionOpenParams {
    pub folders: Vec<PathBuf>,
    pub model: Option<ModelSetting>,
    pub new: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionOpenResult {
    pub session: SessionId,
    pub shown: bool,
    #[serde(default)]
    pub scratch: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionSummary {
    pub session: SessionId,
    pub title: SessionTitle,
    pub folders: Vec<PathBuf>,
    #[serde(default)]
    pub scratch: Option<PathBuf>,
    pub state: SessionState,
    pub waits_for: Option<WaitsFor>,
    pub pull_requests_ended: Option<PullRequestsEnded>,
}

impl SessionSummary {
    pub fn your_folders(&self) -> impl Iterator<Item = &PathBuf> {
        without_scratch(&self.folders, self.scratch.as_ref())
    }
}

pub(crate) fn without_scratch<'a>(
    folders: &'a [PathBuf],
    scratch: Option<&'a PathBuf>,
) -> impl Iterator<Item = &'a PathBuf> {
    folders
        .iter()
        .filter(move |folder| Some(*folder) != scratch)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullRequestsEnded {
    pub how: PullRequestEnd,
    pub at: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionTitle {
    pub yours: Option<String>,
    pub given: Option<GivenTitle>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GivenTitle {
    pub text: String,
    pub from: TitleFrom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TitleFrom {
    Prompt,
    Error,
    PullRequest,
}

impl SessionTitle {
    pub fn shown(&self) -> Option<&str> {
        let given = self.given.as_ref().map(|given| given.text.as_str());
        self.yours.as_deref().or(given)
    }

    pub fn or_folders<'a>(&self, folders: impl IntoIterator<Item = &'a PathBuf>) -> Option<String> {
        let shown = self.shown().map(str::to_string);
        shown.or_else(|| folder_names(folders))
    }
}

pub fn folder_names<'a>(folders: impl IntoIterator<Item = &'a PathBuf>) -> Option<String> {
    let names = folders.into_iter().map(|folder| folder_name(folder));
    let names: Vec<String> = names.collect();
    (!names.is_empty()).then(|| names.join(", "))
}

pub fn folder_name(folder: &Path) -> String {
    folder.file_name().map_or_else(
        || folder.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionState {
    NeedsYou,
    Running,
    #[default]
    Done,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WaitsFor {
    Permission,
    Guess,
    Plan,
    Loop,
    Compare,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionStateChanged {
    pub session: SessionId,
    pub state: SessionState,
    pub waits_for: Option<WaitsFor>,
    pub pull_requests_ended: Option<PullRequestsEnded>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionListResult {
    pub sessions: Vec<SessionSummary>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShowSessionParams {
    pub session: SessionId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InvalidParamsData {
    pub field: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MismatchData {
    pub takod_protocol: u32,
    pub takod_version: String,
    pub arms: u32,
    pub bots: u32,
    pub shells: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DrainingData {
    pub reason: StopReason,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotFoundData {
    pub kind: String,
    pub id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BadFolderData {
    pub path: PathBuf,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecretSetParams {
    pub name: String,
    pub value: String,
}

impl fmt::Debug for SecretSetParams {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("SecretSetParams")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecretNameParams {
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecretCheckResult {
    pub exists: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_never_shows_a_secret_value() {
        let params = SecretSetParams {
            name: "linear-token".to_string(),
            value: "sample-value".to_string(),
        };
        let shown = format!("{params:?}");
        assert!(shown.contains("linear-token"));
        assert!(!shown.contains("sample-value"));
    }
}
