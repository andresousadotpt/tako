use serde::{Deserialize, Serialize};

use crate::client::{CallError, Client};
use crate::learner::{Ability, Question, Share};
use crate::method;
use crate::note::NoteId;
use crate::storage::RepoId;
use crate::types::{Empty, SessionId};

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
}
