use serde::{Deserialize, Serialize};

use crate::client::{CallError, Client};
use crate::method;
use crate::storage::RepoId;
use crate::task::{Task, TaskId};
use crate::types::{Empty, SessionId};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExplainBack {
    pub question: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub about: Option<RiskyFile>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reasons: Vec<String>,
    pub state: ExplainState,
    #[serde(default)]
    pub seconds: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RiskyFile {
    pub repo: RepoId,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "is")]
pub enum ExplainState {
    Ready,
    Open,
    Checking {
        text: String,
        is_second: bool,
    },
    OneGap {
        text: String,
        gap: String,
        at: Option<LineOfCode>,
        can_try_again: bool,
    },
    Right {
        why: String,
        at: Option<LineOfCode>,
    },
    Owed {
        text: Option<String>,
    },
    NotChecked {
        text: String,
        is_second: bool,
    },
    Skipped {
        text: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LineOfCode {
    pub repo: RepoId,
    pub path: String,
    pub line: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum ExplainReply {
    Ask,
    Check { text: String },
    Pick { choice: usize },
    Skip,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskExplainParams {
    pub session: SessionId,
    pub task: TaskId,
    pub reply: ExplainReply,
    pub seconds: u32,
}

impl ExplainBack {
    pub fn is_over(&self) -> bool {
        matches!(
            self.state,
            ExplainState::Right { .. } | ExplainState::Owed { .. } | ExplainState::Skipped { .. }
        )
    }

    pub fn is_shown(&self) -> bool {
        self.state != ExplainState::Ready
    }
}

impl Task {
    pub fn explain_to_wait_for(&self) -> Option<&ExplainBack> {
        self.explain.as_ref().filter(|explain| !explain.is_over())
    }
}

impl Client {
    pub fn explain_back(&self, params: &TaskExplainParams) -> Result<Empty, CallError> {
        self.call_with(method::TASK_EXPLAIN, params)
    }
}
