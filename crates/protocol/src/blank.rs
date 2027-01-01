mod place;

use serde::{Deserialize, Serialize};

use crate::client::{CallError, Client};
use crate::explain::LineOfCode;
use crate::method;
use crate::storage::RepoId;
use crate::task::{Author, Task, TaskId};
use crate::types::{Empty, SessionId};

pub use place::lines_of_your_part;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Blank {
    pub by: Author,
    pub repo: RepoId,
    pub path: String,
    pub line: u32,
    pub name: String,
    pub decide: String,
    pub state: BlankState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub versions: Option<Versions>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Versions {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub yours: Option<String>,
    pub writers: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "is")]
pub enum BlankState {
    New,
    Refused,
    Open,
    Done { check: Option<BlankCheck> },
    NotChecked,
    HandedBack,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlankCheck {
    pub is_right: bool,
    pub why: String,
    pub at: Option<LineOfCode>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlankReply {
    Done,
    HandBack,
    ChangeIt,
    CheckAgain,
    GoOn,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskBlankParams {
    pub session: SessionId,
    pub task: TaskId,
    pub reply: BlankReply,
}

impl Blank {
    pub fn is_open(&self) -> bool {
        self.state == BlankState::Open
    }

    pub fn identifier(&self) -> &str {
        identifier_in(&self.name)
    }
}

pub fn identifier_in(name: &str) -> &str {
    let is_part = |letter: char| letter.is_alphanumeric() || letter == '_' || letter == '$';
    let before_the_arguments = name.split('(').next().unwrap_or_default().trim_end();
    let start = before_the_arguments
        .char_indices()
        .rev()
        .take_while(|(_, letter)| is_part(*letter))
        .last();
    start.map_or("", |(at, _)| &before_the_arguments[at..])
}

impl Task {
    pub fn open_blank(&self) -> Option<&Blank> {
        self.blank.as_ref().filter(|blank| blank.is_open())
    }
}

impl Client {
    pub fn answer_blank(&self, params: &TaskBlankParams) -> Result<Empty, CallError> {
        self.call_with(method::TASK_BLANK, params)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_identifier_is_the_last_word_before_the_arguments() {
        for (name, identifier) in [
            ("giveUp(error, tries)", "giveUp"),
            ("giveUp", "giveUp"),
            ("Client::give_up(&self)", "give_up"),
            ("client.giveUp()", "giveUp"),
            ("(error)", ""),
            ("", ""),
        ] {
            assert_eq!(identifier_in(name), identifier, "{name}");
        }
    }
}
