use serde::{Deserialize, Serialize};

use crate::client::{CallError, Client};
use crate::method;
use crate::storage::RepoId;
use crate::task::Confidence;
use crate::types::Empty;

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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LearnerKnowParams {
    pub repo: RepoId,
    pub path: String,
    pub undo: bool,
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
}
