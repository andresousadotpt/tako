use serde::{Deserialize, Serialize};

use crate::arm::ArmId;
use crate::client::{CallError, Client};
use crate::explain::LineOfCode;
use crate::learner::{Ability, Question, Share};
use crate::method;
use crate::note::NoteId;
use crate::practice::PracticeItem;
use crate::storage::RepoId;
use crate::task::{Confidence, Task, TaskId};
use crate::trace::Trace;
use crate::types::{Empty, SessionId};

pub const MINUTES: [u32; 2] = [25, 50];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Topic {
    pub name: String,
    pub repo: Option<RepoId>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub concepts: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Suggestion {
    pub topic: Topic,
    pub why: WhySuggested,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum WhySuggested {
    StillUnclear {
        note: NoteId,
        at: String,
    },
    JustShipped {
        at: String,
    },
    Skipped {
        debt: String,
        question: Question,
        at: String,
    },
    BlackBox {
        times: u32,
    },
    TooHard {
        items: u32,
    },
    Stale {
        items: u32,
    },
    WeakestAbility {
        ability: Ability,
        right: Share,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Learn {
    pub topic: Topic,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<WhySuggested>,
    pub minutes: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LearningSession {
    pub topic: Topic,
    pub minutes: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hidden_arms: Vec<ArmId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pretest: Option<Pretest>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub form: Option<Form>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub has_no_part_for_you: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pretest_score: Option<PretestScore>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub has_no_path: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trace: Option<Trace>,
    #[serde(default)]
    pub time: TimeUsed,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cleared: Vec<ClearedSkip>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due: Option<Vec<DueItem>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended: Option<Ended>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PretestScore {
    pub right: usize,
    pub of: usize,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimeUsed {
    pub seconds: u32,
    pub has_no_limit: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClearedSkip {
    pub question: Question,
    pub about: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DueItem {
    pub item: PracticeItem,
    pub was_too_hard: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ended {
    pub level_before: u8,
    pub level_now: u8,
    pub items_made: usize,
    pub first_comes_back: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Form {
    ExampleFirst,
    TryFirst,
    WriteItAll,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "is")]
pub enum Pretest {
    Coming,
    NotReady,
    Asks {
        question: usize,
        of: usize,
        text: String,
        choices: Vec<String>,
    },
    Shows {
        answers: Vec<PretestAnswer>,
        look_for: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PretestAnswer {
    pub you: YouSaid,
    pub answer: String,
    pub at: ShownAt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum YouSaid {
    Right,
    Wrong,
    DontKnow,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum ShownAt {
    Code(LineOfCode),
    Page { url: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum PretestReply {
    Pick {
        question: usize,
        choice: usize,
        confidence: Confidence,
    },
    DontKnow {
        question: usize,
    },
    Skip,
    GoOn,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskPretestParams {
    pub session: SessionId,
    pub task: TaskId,
    pub reply: PretestReply,
    pub seconds: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum TimeReply {
    Used { seconds: u32 },
    KeepGoing,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskTimeParams {
    pub session: SessionId,
    pub task: TaskId,
    pub reply: TimeReply,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskDueParams {
    pub session: SessionId,
    pub task: TaskId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LearningSuggestParams {
    pub session: SessionId,
    pub path: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LearningSuggestResult {
    pub rows: Vec<Suggestion>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LearningDismissParams {
    pub note: NoteId,
}

impl Learn {
    pub fn is_only_a_name(&self) -> bool {
        let Topic {
            repo,
            files,
            concepts,
            ..
        } = &self.topic;
        self.why.is_none() && repo.is_none() && files.is_empty() && concepts.is_empty()
    }
}

impl Pretest {
    pub fn is_coming(&self) -> bool {
        *self == Pretest::Coming
    }
}

impl Task {
    pub fn pretest(&self) -> Option<&Pretest> {
        self.learning.as_ref()?.pretest.as_ref()
    }
}

impl Client {
    pub fn suggest_learning(
        &self,
        params: &LearningSuggestParams,
    ) -> Result<LearningSuggestResult, CallError> {
        self.call_with(method::LEARNING_SUGGEST, params)
    }

    pub fn dismiss_learning(&self, note: &NoteId) -> Result<Empty, CallError> {
        let note = note.clone();
        self.call_with(method::LEARNING_DISMISS, &LearningDismissParams { note })
    }

    pub fn use_learning_time(&self, params: &TaskTimeParams) -> Result<Empty, CallError> {
        self.call_with(method::TASK_TIME, params)
    }

    pub fn end_due_items(&self, params: &TaskDueParams) -> Result<Empty, CallError> {
        self.call_with(method::TASK_DUE, params)
    }

    pub fn answer_pretest(&self, params: &TaskPretestParams) -> Result<Empty, CallError> {
        self.call_with(method::TASK_PRETEST, params)
    }
}
