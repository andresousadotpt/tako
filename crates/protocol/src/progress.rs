use serde::{Deserialize, Serialize};

use crate::client::{CallError, Client};
use crate::learner::Share;
use crate::method;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProgressMonthResult {
    pub first_day: String,
    pub shipped: Shipped,
    pub predictions: Predictions,
    pub concepts: ProvenConcepts,
    pub practice: PracticedItems,
    pub learning_took: LearningTime,
    pub pet: Pet,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shipped {
    pub pull_requests: u32,
    pub repos: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Predictions {
    pub this_month: Share,
    pub last_month: Share,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProvenConcepts {
    pub proven: u32,
    pub new: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PracticedItems {
    pub items: u32,
    pub most: Option<MostAnswers>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MostAnswers {
    WhileArmsWorked,
    WithNoArmWorking,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LearningTime {
    pub seconds_in_tasks: u64,
    pub seconds_in_practice: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pet {
    pub mastered: u32,
    pub tentacles: Vec<Tentacle>,
    pub next: Option<NextTentacle>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tentacle {
    pub concept: String,
    pub check_is_due: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NextTentacle {
    pub concept: String,
    pub levels_to_go: u8,
}

impl Client {
    pub fn progress_month(&self) -> Result<ProgressMonthResult, CallError> {
        self.call(method::PROGRESS_MONTH, None)
    }
}
