use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::agent::PermissionMode;
use crate::client::{CallError, Client};
use crate::method;
use crate::storage::{FileError, RepoId};

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct BotId {
    pub repo: Option<RepoId>,
    pub name: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotList {
    pub bots: Vec<Bot>,
    pub not_trusted: Vec<BotsToReview>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bot {
    pub id: BotId,
    pub path: PathBuf,
    pub content: BotContent,
    pub on: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BotContent {
    Fields(BotFields),
    Error(FileError),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotFields {
    pub face: Face,
    pub trigger: BotTrigger,
    pub mode: PermissionMode,
    pub reports: Option<Reports>,
    pub goal: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Face {
    Robot,
    Cat,
    Ghost,
    Frog,
    Initials,
    Image(PathBuf),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reports {
    Notification,
    Tako,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "by", rename_all = "snake_case")]
pub enum BotTrigger {
    You,
    Cron {
        cron: String,
        when: String,
        next: Option<String>,
    },
    YourPullRequests {
        every_ms: u64,
    },
    Command {
        run: String,
        every_ms: u64,
    },
    Webhook {
        events: Vec<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotsToReview {
    pub repo: RepoId,
    pub folder: PathBuf,
    pub count: usize,
}

impl Client {
    pub fn list_bots(&self) -> Result<BotList, CallError> {
        self.call(method::BOT_LIST, None)
    }
}
