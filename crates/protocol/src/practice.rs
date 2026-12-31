use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::client::{CallError, Client};
use crate::method;
use crate::storage::{FileError, RepoId};
use crate::types::{Empty, SessionId};

pub const WORDS_TIMEOUT: Duration = Duration::from_secs(20);
const ANSWER_TIMEOUT: Duration = Duration::from_secs(35);
const TEST_TIMEOUT: Duration = Duration::from_secs(5 * 60);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Format {
    Flashcard,
    Explain,
    Trace,
    OrderLines,
    MultipleChoice,
    Coding,
    BreakIt,
    Drill,
}

impl Format {
    pub fn needs_a_command(self) -> bool {
        matches!(self, Format::Trace | Format::BreakIt | Format::Coding)
    }

    pub fn answer_is_in_the_output(self) -> bool {
        matches!(self, Format::Trace | Format::BreakIt)
    }

    pub fn has_choices(self) -> bool {
        matches!(
            self,
            Format::Trace | Format::BreakIt | Format::MultipleChoice
        )
    }

    pub fn shows_code(self) -> bool {
        matches!(
            self,
            Format::Trace | Format::BreakIt | Format::Coding | Format::Drill
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ItemRef {
    pub repo: Option<RepoId>,
    pub name: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PracticeListResult {
    pub ready: Vec<PracticeItem>,
    pub next: Option<String>,
    pub broken: Vec<FileError>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PracticeItem {
    pub item: ItemRef,
    pub format: Format,
    pub question: String,
    pub code: Option<String>,
    pub error: Option<String>,
    pub has_changed: bool,
    pub asks: Asks,
    pub source: ItemSource,
    pub read_this: Vec<ReadThis>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum Asks {
    Rating { back: String, days: RatingDays },
    Words,
    Choice { choices: Vec<String> },
    Order { lines: Vec<String> },
    Gap { command: Option<String> },
    Drill { command: Option<String> },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum ItemSource {
    Lines {
        path: String,
        lines: String,
        commit: Option<String>,
    },
    Page {
        url: String,
    },
    Command {
        command: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadThis {
    pub url: String,
    pub look_for: String,
    pub minutes: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Recall {
    Forgot,
    WithEffort,
    Easily,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RatingDays {
    pub forgot: String,
    pub with_effort: String,
    pub easily: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PracticeAnswerParams {
    pub item: ItemRef,
    pub reply: PracticeReply,
    pub seconds: u32,
    pub flash_round: Option<SessionId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PracticeOfferParams {
    pub session: SessionId,
    pub seen: Vec<ItemRef>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PracticeOfferResult {
    pub items: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PracticeSkipParams {
    pub session: SessionId,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PracticeQuickItemParams {
    pub seen: Vec<ItemRef>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PracticeQuickItemResult {
    pub item: Option<PracticeItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum PracticeReply {
    Rated {
        recall: Recall,
    },
    Words {
        text: String,
    },
    Choice {
        choice: usize,
    },
    Order {
        lines: Vec<String>,
    },
    Gap {
        text: String,
        shown: ShownGap,
    },
    Drill {
        text: String,
        is_late: bool,
        shown: ShownGap,
    },
    ShowCode,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShownGap {
    pub code: String,
    pub command: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PracticeAnswerResult {
    pub verdict: Verdict,
    pub answer: String,
    pub right: Option<RightAnswer>,
    pub tried: Option<Tried>,
    pub diff: Option<String>,
    pub comes_back: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum Tried {
    Passed {
        says: String,
    },
    Failed {
        says: Option<String>,
        output: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum Verdict {
    Rated,
    Right,
    Close { gap: String },
    Wrong { gap: Option<String> },
    TryAgain,
    RateYourself { days: Option<RatingDays> },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum RightAnswer {
    Choice { choice: usize },
    Order { lines: Vec<String> },
    Gap { text: String },
    Body { text: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PracticeSetAsideParams {
    pub item: ItemRef,
    pub to: SetAside,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum SetAside {
    Flagged,
    TooHard,
    Back { has_changed: bool },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PracticeStopTestParams {
    pub item: ItemRef,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PracticeSourceParams {
    pub item: ItemRef,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PracticeSourceResult {
    pub text: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PracticeOpenDrillParams {
    pub item: ItemRef,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PracticeOpenDrillResult {
    pub above: Vec<String>,
    pub below: Vec<String>,
    pub first_line: usize,
    pub indent: String,
    pub comes_back_late: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PracticeChanged {
    pub ready: usize,
}

impl Client {
    pub fn practice_list(&self) -> Result<PracticeListResult, CallError> {
        self.call(method::PRACTICE_LIST, None)
    }

    pub fn practice_answer(
        &self,
        params: &PracticeAnswerParams,
    ) -> Result<PracticeAnswerResult, CallError> {
        let limit = match &params.reply {
            PracticeReply::Gap { .. } | PracticeReply::Drill { .. } => TEST_TIMEOUT,
            _ => ANSWER_TIMEOUT,
        };
        self.call_with_within(limit, method::PRACTICE_ANSWER, params)
    }

    pub fn practice_offer(
        &self,
        params: &PracticeOfferParams,
    ) -> Result<PracticeOfferResult, CallError> {
        self.call_with(method::PRACTICE_OFFER, params)
    }

    pub fn practice_quick_item(
        &self,
        params: &PracticeQuickItemParams,
    ) -> Result<PracticeQuickItemResult, CallError> {
        self.call_with(method::PRACTICE_QUICK_ITEM, params)
    }

    pub fn practice_skip(&self, params: &PracticeSkipParams) -> Result<Empty, CallError> {
        self.call_with(method::PRACTICE_SKIP, params)
    }

    pub fn practice_stop_test(&self, params: &PracticeStopTestParams) -> Result<Empty, CallError> {
        self.call_with(method::PRACTICE_STOP_TEST, params)
    }

    pub fn practice_set_aside(&self, params: &PracticeSetAsideParams) -> Result<Empty, CallError> {
        self.call_with(method::PRACTICE_SET_ASIDE, params)
    }

    pub fn practice_source(
        &self,
        params: &PracticeSourceParams,
    ) -> Result<PracticeSourceResult, CallError> {
        self.call_with(method::PRACTICE_SOURCE, params)
    }

    pub fn practice_open_drill(
        &self,
        params: &PracticeOpenDrillParams,
    ) -> Result<PracticeOpenDrillResult, CallError> {
        self.call_with(method::PRACTICE_OPEN_DRILL, params)
    }
}
