use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::client::{CallError, Client};
use crate::error::RpcError;
use crate::git_host::HostType;
use crate::session::{ConfirmedWorktree, UncommittedWorktree};
use crate::storage::RepoId;
use crate::types::SessionId;
use crate::{code, method};

pub const READ_TIMEOUT: Duration = Duration::from_secs(60);
pub const CHECK_ENDED_TIMEOUT: Duration = Duration::from_secs(90);
pub const OPEN_TIMEOUT: Duration = Duration::from_secs(300);
pub const MAX_FILES_TO_COMMIT: usize = 100;
pub const MAX_SECRETS: usize = 100;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullRequestGetParams {
    pub session: SessionId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullRequestCheckEndedParams {
    pub session: SessionId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullRequestEditParams {
    pub session: SessionId,
    pub change: DraftChange,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DraftChange {
    Summary { text: String },
    Title { worktree: PathBuf, title: String },
    CommitMessage { worktree: PathBuf, text: String },
    Order { worktrees: Vec<PathBuf> },
    Include { worktree: PathBuf, included: bool },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullRequestOpenParams {
    pub session: SessionId,
    pub revision: u64,
    pub passed_secrets: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeepWorktreeParams {
    pub session: SessionId,
    pub worktree: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeleteWorktreeParams {
    pub session: SessionId,
    pub discard: ConfirmedWorktree,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullRequests {
    pub session: SessionId,
    pub draft: Draft,
    pub sending: bool,
    pub progress: Vec<RepoProgress>,
    pub pull_requests: Vec<OpenedPullRequest>,
    pub ended: Vec<EndedPullRequest>,
    pub left_worktrees: Vec<UncommittedWorktree>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EndedPullRequest {
    pub url: String,
    pub how: PullRequestEnd,
    pub at: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Draft {
    pub revision: u64,
    pub summary: String,
    pub repos: Vec<DraftRepo>,
}

impl PullRequests {
    pub fn pull_request_of(&self, worktree: &Path) -> Option<&OpenedPullRequest> {
        let mut opened = self.pull_requests.iter();
        opened.find(|opened| opened.worktree == worktree)
    }
}

impl Draft {
    pub fn has_no_summary(&self) -> bool {
        self.summary.trim().is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftRepo {
    pub worktree: PathBuf,
    pub repo: RepoId,
    pub included: bool,
    pub added_later: bool,
    pub title: String,
    pub commit_message: String,
    pub branch: String,
    pub has_remote: bool,
    pub push_to: Option<String>,
    pub several_push_urls: bool,
    pub lfs_server: LfsServer,
    pub host: Option<String>,
    pub project: Option<String>,
    pub host_type: Option<HostType>,
    pub base: Option<String>,
    pub worktree_revision: u64,
    pub files_to_commit: Vec<String>,
    pub more_files: u32,
    pub new_commits: u32,
    pub own_commits: Option<u32>,
    pub hooks_off: bool,
    pub on_other_branch: bool,
    pub is_as_tako_left_it: bool,
    pub is_pushed: bool,
    pub ended: Option<PullRequestEnd>,
    pub failed: Option<FailedStep>,
}

impl DraftRepo {
    pub fn is_on_another_kind_of_host(&self) -> bool {
        self.host_type == Some(HostType::Other)
    }

    pub fn can_open_a_pull_request(&self) -> bool {
        self.has_remote && !self.is_on_another_kind_of_host()
    }

    pub fn has_new_work(&self) -> bool {
        !self.files_to_commit.is_empty() || self.new_commits > 0
    }

    pub fn has_ended_with_nothing_new(&self) -> bool {
        self.ended.is_some() && !self.has_new_work()
    }

    pub fn needs_a_commit_message(&self) -> bool {
        !self.files_to_commit.is_empty() && self.commit_message.trim().is_empty()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PullRequestEnd {
    Merged,
    Closed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LfsServer {
    None,
    Other { place: String },
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SendStep {
    Commit,
    Push,
    Open,
    Link,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FailedStep {
    pub step: SendStep,
    pub reason: FailedStepReason,
    pub command: Option<String>,
    pub exit: Option<i32>,
    pub output: String,
    pub secrets: Vec<PossibleSecret>,
    pub more_secrets: u32,
    pub push_change: Option<Box<PushChange>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PushChange {
    pub place: PushPlace,
    pub you_saw: Option<String>,
    pub now: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PushPlace {
    PushUrl,
    LfsServer,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoProgress {
    pub worktree: PathBuf,
    #[serde(default)]
    pub had_a_pull_request: bool,
    #[serde(default)]
    pub had_ended: bool,
    #[serde(default)]
    pub added_later: bool,
    pub doing: Option<SendStep>,
    pub done: Option<SendStep>,
}

impl RepoProgress {
    pub fn opens_a_pull_request(&self) -> bool {
        !self.had_a_pull_request || self.had_ended
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FailedStepReason {
    Changed,
    Merged,
    Closed,
    Secret,
    Rejected,
    Command,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenedPullRequest {
    pub worktree: PathBuf,
    pub repo: RepoId,
    pub project: String,
    pub host_type: HostType,
    pub number: u64,
    pub url: String,
    pub title: String,
    pub base: String,
    pub branch: String,
    pub commit: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CantOpenReason {
    Revision,
    NoRepo,
    NoSummary,
    NoCommitMessage,
    ArmInTurn,
    OtherBranch,
    SeveralPushUrls,
    Secret,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PossibleSecret {
    pub id: String,
    pub repo: RepoId,
    pub worktree: PathBuf,
    pub path: String,
    pub line: u32,
    pub text: String,
    pub commit: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CantOpenData {
    pub reason: CantOpenReason,
    pub repo: Option<RepoId>,
    pub secrets: Vec<PossibleSecret>,
    pub more_secrets: u32,
}

impl CantOpenData {
    pub fn because(reason: CantOpenReason) -> CantOpenData {
        CantOpenData {
            reason,
            repo: None,
            secrets: Vec::new(),
            more_secrets: 0,
        }
    }

    fn message(&self) -> &'static str {
        match self.reason {
            CantOpenReason::Revision => "The changes aren't the ones you saw. Look at them again.",
            CantOpenReason::NoRepo => "No repo is selected.",
            CantOpenReason::NoSummary => "Write the PR summary first.",
            CantOpenReason::NoCommitMessage => "Write a commit message first.",
            CantOpenReason::ArmInTurn => "An arm is in a turn. Wait until it ends.",
            CantOpenReason::OtherBranch => "The worktree isn't on the arm's branch.",
            CantOpenReason::SeveralPushUrls => {
                "The repo's remote has more than one push URL. Keep one, then try again."
            }
            CantOpenReason::Secret => "The changes may have a secret.",
        }
    }
}

impl RpcError {
    pub fn system_protection_is_off_for_pushes() -> RpcError {
        let message = "Pushes need System Integrity Protection, and it's off on this Mac. Without it, tako can't tell its own app from another program. Turn it on in macOS Recovery.";
        RpcError::new(code::ONLY_THE_APP, message)
    }

    pub fn cant_open(data: CantOpenData) -> RpcError {
        RpcError::new(code::CANT_OPEN, data.message()).with_data(data)
    }
}

impl Client {
    pub fn pull_requests(&self, session: &SessionId) -> Result<PullRequests, CallError> {
        let params = PullRequestGetParams {
            session: session.clone(),
        };
        self.call_with_within(READ_TIMEOUT, method::PULL_REQUEST_GET, &params)
    }

    pub fn check_ended(&self, session: &SessionId) -> Result<PullRequests, CallError> {
        let params = PullRequestCheckEndedParams {
            session: session.clone(),
        };
        self.call_with_within(
            CHECK_ENDED_TIMEOUT,
            method::PULL_REQUEST_CHECK_ENDED,
            &params,
        )
    }

    pub fn edit_pull_requests(
        &self,
        params: &PullRequestEditParams,
    ) -> Result<PullRequests, CallError> {
        self.call_as_app_within(READ_TIMEOUT, method::PULL_REQUEST_EDIT, params)
    }

    pub fn keep_worktree(&self, params: &KeepWorktreeParams) -> Result<PullRequests, CallError> {
        self.call_as_app_within(READ_TIMEOUT, method::PULL_REQUEST_KEEP_WORKTREE, params)
    }

    pub fn delete_worktree(
        &self,
        params: &DeleteWorktreeParams,
    ) -> Result<PullRequests, CallError> {
        self.call_as_app_within(OPEN_TIMEOUT, method::PULL_REQUEST_DELETE_WORKTREE, params)
    }

    pub fn open_pull_requests(
        &self,
        params: &PullRequestOpenParams,
    ) -> Result<PullRequests, CallError> {
        self.call_as_app_within(OPEN_TIMEOUT, method::PULL_REQUEST_OPEN, params)
    }
}
