use serde::{Deserialize, Serialize};

use crate::client::{CallError, Client};
use crate::method;
use crate::storage::RepoId;
use crate::task::{Task, TaskId};
use crate::types::SessionId;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Trace {
    pub follow: String,
    pub files: Vec<MapFile>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub imports: Vec<(usize, usize)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hops: Vec<Hop>,
    pub now: TraceNow,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub about_your_guess: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_change: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MapFile {
    pub repo: RepoId,
    pub path: String,
    pub lines: usize,
    pub you_knew_it: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hop {
    pub file: usize,
    pub line: u32,
    pub name: String,
    pub how: HowFound,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HowFound {
    AtOnce,
    WithAHint,
    OnTheSecondTry,
    Shown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "is")]
pub enum TraceNow {
    Asks {
        question: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        hint: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        not_in: Option<usize>,
    },
    Ended,
    Over,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum TraceReply {
    ItsHere { file: usize },
    Words { text: String },
    Hint,
    ShowMe,
    Skip,
    GoOn,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskTraceParams {
    pub session: SessionId,
    pub task: TaskId,
    pub hop: usize,
    pub reply: TraceReply,
    pub seconds: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskTraceResult {
    pub is_an_answer: bool,
}

impl HowFound {
    pub fn is_yours(self) -> bool {
        self != HowFound::Shown
    }
}

impl Trace {
    pub fn found(&self) -> usize {
        self.hops.iter().filter(|hop| hop.how.is_yours()).count()
    }

    pub fn asks(&self) -> bool {
        matches!(self.now, TraceNow::Asks { .. })
    }
}

impl Task {
    pub fn trace(&self) -> Option<&Trace> {
        self.learning.as_ref()?.trace.as_ref()
    }
}

impl Client {
    pub fn answer_trace(&self, params: &TaskTraceParams) -> Result<TaskTraceResult, CallError> {
        self.call_with(method::TASK_TRACE, params)
    }
}
