use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::client::{CallError, Client};
use crate::method;
use crate::storage::RepoId;
use crate::types::SessionId;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoryGetParams {
    pub session: SessionId,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffStory {
    pub why: Vec<Why>,
    pub main: Vec<StoryEntry>,
    pub side_effects: Vec<StoryEntry>,
    pub revision: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Why {
    pub text: String,
    pub repo: Option<RepoId>,
    pub from: WhyFrom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WhyFrom {
    Writer,
    Prompt,
    Title,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoryEntry {
    pub repo: RepoId,
    pub worktree: PathBuf,
    pub what: Option<String>,
    pub paths: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoryChanged {
    pub session: SessionId,
    pub revision: u64,
}

impl Client {
    pub fn diff_story(&self, session: &SessionId) -> Result<DiffStory, CallError> {
        let params = StoryGetParams {
            session: session.clone(),
        };
        self.call_with(method::STORY_GET, &params)
    }
}
