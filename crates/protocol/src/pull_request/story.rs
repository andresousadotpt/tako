use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::link::PullRequestLink;
use crate::client::{CallError, Client};
use crate::git_host::HostNotReadyData;
use crate::method;
use crate::types::{Empty, PullRequestsEnded, SessionId};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullRequestReadParams {
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullRequestReadResult {
    pub session: SessionId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullRequestReadAgainParams {
    pub session: SessionId,
    pub folder: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullRequestShowNewCommitsParams {
    pub session: SessionId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullRequestToRead {
    pub link: PullRequestLink,
    pub reading: PullRequestReading,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PullRequestReading {
    Loading,
    NeedsAFolder,
    NotReady { problem: Box<HostNotReadyData> },
    NotFound,
    Failed { output: String },
    Done { pull_request: Box<ReadPullRequest> },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadPullRequest {
    pub worktree: PathBuf,
    pub title: String,
    pub author: Option<String>,
    pub base: String,
    pub branch: String,
    pub ended: Option<PullRequestsEnded>,
    pub new_commits: u32,
    #[serde(default)]
    pub commits_replaced: bool,
    #[serde(default)]
    pub fetch_failed: Option<String>,
}

impl ReadPullRequest {
    pub fn has_news(&self) -> bool {
        self.new_commits > 0 || self.commits_replaced
    }
}

impl PullRequestToRead {
    pub fn done(&self) -> Option<&ReadPullRequest> {
        match &self.reading {
            PullRequestReading::Done { pull_request } => Some(pull_request),
            _ => None,
        }
    }
}

impl Client {
    pub fn read_pull_request(
        &self,
        link: &PullRequestLink,
    ) -> Result<PullRequestReadResult, CallError> {
        let params = PullRequestReadParams {
            url: link.to_string(),
        };
        self.call_as_app(method::PULL_REQUEST_READ, &params)
    }

    pub fn read_pull_request_again(
        &self,
        session: &SessionId,
        folder: Option<PathBuf>,
    ) -> Result<Empty, CallError> {
        let params = PullRequestReadAgainParams {
            session: session.clone(),
            folder,
        };
        self.call_as_app(method::PULL_REQUEST_READ_AGAIN, &params)
    }

    pub fn show_new_commits(&self, session: &SessionId) -> Result<Empty, CallError> {
        let params = PullRequestShowNewCommitsParams {
            session: session.clone(),
        };
        self.call_as_app(method::PULL_REQUEST_SHOW_NEW_COMMITS, &params)
    }
}
