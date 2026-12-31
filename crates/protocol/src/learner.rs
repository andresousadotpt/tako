use serde::{Deserialize, Serialize};

use crate::client::{CallError, Client};
use crate::method;
use crate::storage::RepoId;
use crate::task::Confidence;
use crate::types::{Empty, SessionId};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ability {
    Understanding,
    Reading,
    Debugging,
}

impl Ability {
    pub const ALL: [Ability; 3] = [Ability::Understanding, Ability::Reading, Ability::Debugging];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Question {
    Guess,
    Hypothesis,
    ExplainBack,
    Blank,
    Practice,
    FlashRound,
    Review,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HowSkipped {
    Skipped,
    Peeked,
    HandedBack,
    LearningOff,
    NotChecked,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillDial {
    None,
    Small,
    Medium,
    Large,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum Area {
    Code { repo: RepoId, path: String },
    Concept { name: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LearnerAreaParams {
    pub area: Area,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LearnerAreaResult {
    pub level: u8,
    pub is_known: bool,
    pub check_is_due: bool,
    pub last_proven: Option<String>,
    pub skill_dial: SkillDial,
    pub abilities: Vec<AbilityShare>,
    pub weakest: Ability,
    pub calibration: Vec<ConfidenceShare>,
    pub tasks_you_took_part_in: TaskShare,
    pub black_boxes: u32,
    pub debts: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AbilityShare {
    pub ability: Ability,
    pub right: Share,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfidenceShare {
    pub confidence: Confidence,
    pub right: Share,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Share {
    pub answers: u32,
    pub percent: Option<u8>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskShare {
    pub tasks: u32,
    pub percent: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LearnerKnowParams {
    pub repo: RepoId,
    pub path: String,
    pub undo: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LearnerReadParams {
    pub session: SessionId,
    pub repo: RepoId,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LearnerWroteParams {
    pub session: SessionId,
    pub repo: RepoId,
    pub path: String,
    pub lines: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LearnerDebtResult {
    pub black_boxes: Vec<BlackBox>,
    pub skipped: Vec<SkippedLearning>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlackBox {
    pub repo: RepoId,
    pub path: String,
    pub times: u32,
    pub since: String,
    pub session: Option<SessionId>,
    pub learning_off: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkippedLearning {
    pub debt: String,
    pub question: Question,
    pub at: String,
    pub repo: Option<RepoId>,
    pub files: Vec<String>,
    pub concepts: Vec<String>,
    pub session: Option<SessionId>,
    pub how: Option<HowSkipped>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LearnerClearParams {
    pub debt: String,
    pub text: String,
    pub is_second: bool,
    pub seconds: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum LearnerClearResult {
    Right { why: Option<String> },
    Gap { gap: Option<String> },
    NotChecked { why: WhyNotChecked },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WhyNotChecked {
    NoAgentIsReady,
    AgentsCantReadTheFile,
    NoAnswer,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LearnerReminderParams {
    pub session: SessionId,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LearnerReminderResult {
    pub reminder: Option<DebtReminder>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DebtReminder {
    pub items: u32,
    pub oldest: SkippedLearning,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LearnerStateResult {
    pub knows_you: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LearnerChanged {
    pub repos: Vec<RepoId>,
    pub concepts: Vec<String>,
}

impl Client {
    pub fn learner_area(&self, area: &Area) -> Result<LearnerAreaResult, CallError> {
        let params = LearnerAreaParams { area: area.clone() };
        self.call_with(method::LEARNER_AREA, &params)
    }

    pub fn learner_know(&self, params: &LearnerKnowParams) -> Result<Empty, CallError> {
        self.call_with(method::LEARNER_KNOW, params)
    }

    pub fn learner_read(&self, params: &LearnerReadParams) -> Result<Empty, CallError> {
        self.call_with(method::LEARNER_READ, params)
    }

    pub fn learner_wrote(&self, params: &LearnerWroteParams) -> Result<Empty, CallError> {
        self.call_with(method::LEARNER_WROTE, params)
    }

    pub fn learner_clear(
        &self,
        params: &LearnerClearParams,
    ) -> Result<LearnerClearResult, CallError> {
        self.call_with(method::LEARNER_CLEAR, params)
    }

    pub fn learner_debt(&self) -> Result<LearnerDebtResult, CallError> {
        self.call(method::LEARNER_DEBT, None)
    }

    pub fn learner_reminder(
        &self,
        session: &SessionId,
    ) -> Result<LearnerReminderResult, CallError> {
        let session = session.clone();
        self.call_with(method::LEARNER_REMINDER, &LearnerReminderParams { session })
    }

    pub fn learner_reminded(&self, session: &SessionId) -> Result<Empty, CallError> {
        let session = session.clone();
        self.call_with(method::LEARNER_REMINDED, &LearnerReminderParams { session })
    }

    pub fn learner_state(&self) -> Result<LearnerStateResult, CallError> {
        self.call(method::LEARNER_STATE, None)
    }

    pub fn learner_reset(&self) -> Result<Empty, CallError> {
        self.call(method::LEARNER_RESET, None)
    }
}
