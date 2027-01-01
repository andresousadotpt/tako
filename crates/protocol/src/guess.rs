use serde::{Deserialize, Serialize};

use crate::arm::ArmId;
use crate::client::{CallError, Client};
use crate::method;
use crate::storage::RepoId;
use crate::task::{Confidence, Task, TaskId};
use crate::types::{Empty, SessionId};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Guess {
    pub question: String,
    pub answer_with: AnswerWith,
    pub state: GuessState,
    #[serde(default)]
    pub seconds: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub arms_before: Vec<ArmId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub found_by: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum AnswerWith {
    Words,
    Choice { choices: Vec<String> },
    Files,
    YesOrNo,
}

pub const YES_OR_NO: [&str; 2] = ["Yes", "No"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "is")]
pub enum GuessState {
    Coming,
    Open,
    Guessed {
        answer: GuessAnswer,
        confidence: Confidence,
    },
    Gap,
    Peeked,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum GuessAnswer {
    Words { text: String },
    Choice { choice: usize },
    Files { files: Vec<GuessedFile> },
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct GuessedFile {
    pub repo: RepoId,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum GuessReply {
    Guess {
        answer: GuessAnswer,
        confidence: Confidence,
    },
    DontKnow,
    Peek,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskAnswerParams {
    pub session: SessionId,
    pub task: TaskId,
    pub reply: GuessReply,
    pub seconds: u32,
}

impl Guess {
    pub fn is_open(&self) -> bool {
        self.state == GuessState::Open
    }

    pub fn is_coming(&self) -> bool {
        self.state == GuessState::Coming
    }
}

impl Task {
    pub fn open_guess(&self) -> Option<&Guess> {
        self.guess.as_ref().filter(|guess| guess.is_open())
    }

    pub fn guess_to_wait_for(&self) -> Option<&Guess> {
        let waits = |guess: &&Guess| guess.is_open() || guess.is_coming();
        self.guess.as_ref().filter(waits)
    }

    pub fn hides(&self, arm: &ArmId) -> bool {
        let learning = self.learning.as_ref();
        let of_a_guess = self.guess_to_wait_for();
        learning.is_some_and(|learning| learning.hidden_arms.contains(arm))
            || of_a_guess.is_some_and(|guess| !guess.arms_before.contains(arm))
    }
}

impl Client {
    pub fn answer_guess(&self, params: &TaskAnswerParams) -> Result<Empty, CallError> {
        self.call_with(method::TASK_ANSWER, params)
    }
}
