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
    Pretest,
    Trace,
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
    #[serde(default)]
    pub practice_items: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub about: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shows_up: Vec<WhereItShowsUp>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WhereItShowsUp {
    pub repo: RepoId,
    pub path: String,
    pub level: u8,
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
pub struct LearnerMapParams {
    pub repo: RepoId,
    pub folder: String,
    pub filter: String,
    pub sort: MapSort,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MapSort {
    #[default]
    KnownLeast,
    KnownBest,
    NewestChange,
    Path,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LearnerMapResult {
    pub counted: CountedLines,
    pub known_percent: u8,
    pub unread_percent: u8,
    pub cant_save: Option<String>,
    pub boxes: Vec<MapArea>,
    pub smaller_boxes: u32,
    pub smaller_lines: u32,
    pub rows: Vec<MapArea>,
    pub files_and_folders: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum CountedLines {
    Counting,
    Counted,
    CantCount { why: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MapArea {
    pub path: String,
    pub files: u32,
    pub lines: u32,
    pub level: u8,
    pub you_wrote_most: bool,
    pub you_opened_one: bool,
    pub black_boxes: u32,
    pub is_high_stakes: bool,
    pub last_change: Option<LastChange>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LastChange {
    pub at: String,
    pub by_arm: Option<String>,
    pub by_you: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LearnerReposResult {
    pub repos: Vec<RepoOnTheMap>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoOnTheMap {
    pub repo: RepoId,
    pub this_month: bool,
    pub known_percent: Option<u8>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkedOn {
    #[default]
    ThisMonth,
    ThisWeek,
    AnyTime,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GraphShow {
    #[default]
    Everything,
    ChangedThisWeek,
    AreasYouKnow,
    WithYourNotes,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LearnerGraphParams {
    pub repo: Option<RepoId>,
    pub worked_on: WorkedOn,
    pub show: GraphShow,
    pub search: String,
    pub open: Option<Vec<RepoId>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LearnerGraphResult {
    pub repos: u32,
    pub worked_on: u32,
    pub known_percent: u8,
    pub concepts: u32,
    pub open: Vec<RepoId>,
    pub other_repos: Vec<RepoId>,
    pub more_repos: u32,
    pub nodes: Vec<GraphNode>,
    pub links: Vec<GraphLink>,
    pub shown: ShownAreas,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShownAreas {
    pub changed_this_week: u32,
    pub you_know: u32,
    pub with_your_notes: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum GraphNode {
    Concept {
        name: String,
        level: u8,
    },
    Code {
        repo: RepoId,
        path: String,
        level: u8,
    },
    ClosedRepo {
        repo: RepoId,
        known_percent: u8,
        areas: u32,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphLink {
    pub from: u32,
    pub to: u32,
    #[serde(flatten)]
    pub is: LinkIs,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum LinkIs {
    Tag,
    Import,
    Bridge { known_in: RepoId },
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LearnerReplayResult {
    pub steps: Vec<ReplayStep>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplayStep {
    pub at: String,
    pub why: WhyItMoved,
    pub moved: Vec<LevelChange>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LevelChange {
    pub area: Area,
    pub before: u8,
    pub after: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum WhyItMoved {
    Answered { question: Question, was_right: bool },
    Read,
    Wrote,
    YouKnow,
    TookItBack,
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

    pub fn learner_map(&self, params: &LearnerMapParams) -> Result<LearnerMapResult, CallError> {
        self.call_with(method::LEARNER_MAP, params)
    }

    pub fn learner_repos(&self) -> Result<LearnerReposResult, CallError> {
        self.call(method::LEARNER_REPOS, None)
    }

    pub fn learner_graph(
        &self,
        params: &LearnerGraphParams,
    ) -> Result<LearnerGraphResult, CallError> {
        self.call_with(method::LEARNER_GRAPH, params)
    }

    pub fn learner_replay(&self) -> Result<LearnerReplayResult, CallError> {
        self.call(method::LEARNER_REPLAY, None)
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
