use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::agent::PermissionMode;
use crate::client::{CallError, Client};
use crate::method;
use crate::schedule::Late;
use crate::storage::{FileError, RepoId};
use crate::types::{Empty, SessionId};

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
    pub waits_in_line: bool,
    pub paused: Option<String>,
    pub cant_check: Option<CantCheck>,
    pub webhook: Option<BotWebhook>,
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
pub struct BotAnswerParams {
    pub run: SessionId,
    pub answer: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotSetOnParams {
    pub bot: BotId,
    pub on: bool,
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
    pub pull_request: Option<String>,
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

    pub fn answer_bot(&self, answer: &BotAnswerParams) -> Result<Empty, CallError> {
        self.call(method::BOT_ANSWER, serde_json::to_value(answer).ok())
    }

    pub fn set_bot_on(&self, params: &BotSetOnParams) -> Result<Empty, CallError> {
        self.call_as_app(method::BOT_SET_ON, params)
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
