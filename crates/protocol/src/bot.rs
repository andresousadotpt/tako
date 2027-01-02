pub mod setup;

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use self::setup::{BotKnowledge, BotRules, ReadsOthers};
use crate::agent::PermissionMode;
use crate::client::{CallError, Client};
use crate::pull_request::PullRequestEnd;
use crate::schedule::Late;
use crate::storage::{FileError, RepoId};
use crate::types::{Empty, SessionId};
use crate::{file_name, method};

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct BotId {
    pub repo: Option<RepoId>,
    pub name: String,
}

impl BotId {
    pub fn shown_name(&self) -> String {
        file_name::in_words(&self.name)
    }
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
    pub newest: Option<BotRun>,
    pub waits_in_line: bool,
    pub paused: Option<String>,
    pub cant_check: Option<CantCheck>,
    pub missing_server: Option<String>,
    pub webhook: Option<BotWebhook>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BotContent {
    Fields(Box<BotFields>),
    Error(FileError),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotFields {
    pub face: Face,
    pub trigger: BotTrigger,
    pub mode: PermissionMode,
    pub reports: Option<Reports>,
    pub goal: String,
    pub repos: Vec<String>,
    pub loop_name: Option<String>,
    pub knowledge: BotKnowledge,
    pub mcp: Vec<String>,
    pub permissions: BotRules,
    pub reads_others: Option<ReadsOthers>,
    pub hash: String,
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotParams {
    pub bot: BotId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotStarted {
    pub run: SessionId,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotRuns {
    pub runs: Vec<BotRun>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotRun {
    pub run: SessionId,
    pub started_by: StartedBy,
    pub started: String,
    pub ended: Option<String>,
    pub state: BotRunState,
    pub report: Option<String>,
    pub why: Option<String>,
    pub question: Option<BotQuestion>,
    pub problems: Vec<String>,
    pub refusals: Vec<Refusal>,
    pub only_the_agents_sandbox: Option<String>,
    pub config_changes: Vec<ConfigChange>,
    pub work: Option<BotWork>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartedBy {
    You,
    Message {
        text: String,
    },
    Timer {
        due: String,
        late: Option<Late>,
    },
    PullRequests {
        changes: Vec<PullRequestChange>,
    },
    Command {
        output: String,
    },
    Webhook {
        events: Vec<GitHubEvent>,
        left_out: usize,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullRequestChange {
    pub url: String,
    pub title: String,
    pub number: u64,
    pub head: Option<PullRequestHead>,
    pub what: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullRequestHead {
    pub branch: String,
    pub commit: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitHubEvent {
    pub name: String,
    pub action: Option<String>,
    pub sender: Option<String>,
    pub repo: Option<String>,
    pub link: Option<String>,
    pub title: Option<String>,
    pub result: Option<String>,
    pub branch: Option<String>,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotWebhook {
    pub url: String,
    pub secret: String,
    pub has_secret: bool,
    pub cant_listen: Option<String>,
    pub reached: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CantCheck {
    pub why: String,
    pub last: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BotRunState {
    Working,
    Stuck,
    Done,
    Failed,
    Stopped,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotQuestion {
    pub text: String,
    pub choices: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotSendParams {
    pub bot: BotId,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotAllowParams {
    pub run: SessionId,
    pub what: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotAnswerParams {
    pub run: SessionId,
    pub answer: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotSetOnParams {
    pub bot: BotId,
    pub on: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotMemory {
    pub waiting: Vec<WaitingFact>,
    pub changes: Vec<MemoryChange>,
    pub facts: Vec<KnownFact>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WaitingFact {
    pub bot: BotId,
    pub name: String,
    pub description: String,
    pub text: String,
    pub from: Option<String>,
    pub change: WaitingChange,
    pub reads_like_an_order: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WaitingChange {
    Add,
    Replace(KnownFact),
    Remove(KnownFact),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KnownFact {
    pub name: String,
    pub description: String,
    pub text: String,
    pub source: FactSource,
    pub from: Option<String>,
    pub created: String,
    pub last_used: String,
    pub stale: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FactSource {
    Chat,
    Answer,
    Outside,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoryChange {
    pub bot: BotId,
    pub change: String,
    pub when: String,
    pub did: MemoryDid,
    pub about: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoryDid {
    Saved,
    Changed,
    Forgot,
    Kept,
    Dropped,
    TidiedUp,
    TookBack,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotMemoryParams {
    pub bot: Option<BotId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeepFactParams {
    pub bot: BotId,
    pub fact: String,
    pub description: Option<String>,
    pub text: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DropFactParams {
    pub bot: BotId,
    pub fact: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UndoMemoryParams {
    pub bot: BotId,
    pub change: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Refusal {
    pub what: String,
    pub allowed_by: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigChange {
    pub file: PathBuf,
    pub field: String,
    pub before: Option<String>,
    pub after: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotWork {
    pub folder: PathBuf,
    pub branch: Option<String>,
    pub commit: Option<String>,
    pub changes: Option<BotChanges>,
    pub pull_request: Option<String>,
    pub pull_request_ended: Option<PullRequestEnd>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotChanges {
    pub commits: usize,
    pub files: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum SandboxCheck {
    Ready,
    Missing { reason: String },
}

impl Client {
    pub fn list_bots(&self) -> Result<BotList, CallError> {
        self.call(method::BOT_LIST, None)
    }

    pub fn run_bot(&self, bot: &BotId) -> Result<BotStarted, CallError> {
        self.call(method::BOT_RUN, params(bot))
    }

    pub fn send_to_bot(&self, params: &BotSendParams) -> Result<BotStarted, CallError> {
        self.call_with(method::BOT_SEND, params)
    }

    pub fn allow_and_run_bot(&self, params: &BotAllowParams) -> Result<BotStarted, CallError> {
        self.call_as_app(method::BOT_ALLOW_AND_RUN, params)
    }

    pub fn answer_bot(&self, answer: &BotAnswerParams) -> Result<Empty, CallError> {
        self.call(method::BOT_ANSWER, serde_json::to_value(answer).ok())
    }

    pub fn bot_memory(&self, params: &BotMemoryParams) -> Result<BotMemory, CallError> {
        self.call_with(method::BOT_MEMORY_LIST, params)
    }

    pub fn keep_bot_fact(&self, params: &KeepFactParams) -> Result<Empty, CallError> {
        self.call_as_app(method::BOT_MEMORY_KEEP, params)
    }

    pub fn drop_bot_fact(&self, params: &DropFactParams) -> Result<Empty, CallError> {
        self.call_as_app(method::BOT_MEMORY_DROP, params)
    }

    pub fn undo_bot_memory(&self, params: &UndoMemoryParams) -> Result<Empty, CallError> {
        self.call_as_app(method::BOT_MEMORY_UNDO, params)
    }

    pub fn set_bot_on(&self, params: &BotSetOnParams) -> Result<Empty, CallError> {
        self.call_as_app(method::BOT_SET_ON, params)
    }

    pub fn delete_bot(&self, bot: &BotId) -> Result<Empty, CallError> {
        self.call_as_app(method::BOT_DELETE, &BotParams { bot: bot.clone() })
    }

    pub fn stop_bot(&self, bot: &BotId) -> Result<Empty, CallError> {
        self.call(method::BOT_STOP, params(bot))
    }

    pub fn bot_runs(&self, bot: &BotId) -> Result<BotRuns, CallError> {
        self.call(method::BOT_RUNS, params(bot))
    }

    pub fn check_sandbox(&self) -> Result<SandboxCheck, CallError> {
        self.call(method::SANDBOX_CHECK, None)
    }
}

fn params(bot: &BotId) -> Option<Value> {
    serde_json::to_value(BotParams { bot: bot.clone() }).ok()
}
