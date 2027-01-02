use std::io;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::{BotId, Face, Reports};
use crate::agent::PermissionMode;
use crate::client::{CallError, Client};
use crate::method;
use crate::types::Empty;

const SECRET_BYTES: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadsOthers {
    ItsTrigger,
    ItsMcpServers,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotKnowledge {
    pub library: bool,
    pub notes: bool,
    pub paths: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotRules {
    pub allow: Vec<String>,
    pub ask: Vec<String>,
    pub deny: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "by", rename_all = "snake_case")]
pub enum NewTrigger {
    You,
    Cron { cron: String },
    YourPullRequests { every: String },
    Command { run: String, every: String },
    Webhook { events: Vec<String> },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum BotPlace {
    You { repo: Option<String> },
    Repo { folder: PathBuf },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotAddParams {
    pub name: String,
    pub goal: String,
    pub trigger: NewTrigger,
    pub place: BotPlace,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotAdded {
    pub bot: BotId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "field", content = "value", rename_all = "snake_case")]
pub enum BotChange {
    Goal(String),
    Face(Face),
    Trigger(NewTrigger),
    Repos(Vec<String>),
    Loop(Option<String>),
    Knowledge(BotKnowledge),
    Mcp(Vec<String>),
    Mode(PermissionMode),
    Permissions(BotRules),
    Reports(Option<Reports>),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotSaveParams {
    pub bot: BotId,
    pub hash: String,
    pub change: BotChange,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotSetFaceParams {
    pub bot: BotId,
    pub hash: String,
    pub png: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotSaved {
    pub hash: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangeFactParams {
    pub bot: BotId,
    pub fact: String,
    pub description: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForgetFactParams {
    pub bot: BotId,
    pub fact: String,
}

pub fn new_webhook_secret() -> io::Result<String> {
    let mut bytes = [0u8; SECRET_BYTES];
    getrandom::fill(&mut bytes).map_err(io::Error::other)?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

impl Client {
    pub fn add_bot(&self, params: &BotAddParams) -> Result<BotAdded, CallError> {
        self.call_as_app(method::BOT_ADD, params)
    }

    pub fn save_bot(&self, params: &BotSaveParams) -> Result<BotSaved, CallError> {
        self.call_as_app(method::BOT_SAVE, params)
    }

    pub fn set_bot_face(&self, params: &BotSetFaceParams) -> Result<BotSaved, CallError> {
        self.call_as_app(method::BOT_SET_FACE, params)
    }

    pub fn change_bot_fact(&self, params: &ChangeFactParams) -> Result<Empty, CallError> {
        self.call_as_app(method::BOT_MEMORY_CHANGE, params)
    }

    pub fn forget_bot_fact(&self, params: &ForgetFactParams) -> Result<Empty, CallError> {
        self.call_as_app(method::BOT_MEMORY_FORGET, params)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_secrets_are_never_the_same() {
        let (one, other) = (new_webhook_secret().unwrap(), new_webhook_secret().unwrap());
        assert_eq!(one.len(), 2 * SECRET_BYTES);
        assert_ne!(one, other);
    }
}
