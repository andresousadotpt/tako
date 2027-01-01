use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::client::{CallError, Client};
use crate::method;
use crate::storage::{FileError, RepoId};
use crate::types::Empty;

pub const RUNS_IN_A_ROW: usize = 7;

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ScheduleId {
    pub repo: Option<RepoId>,
    pub name: String,
}

impl ScheduleId {
    pub fn shown_name(&self) -> String {
        let words = self.name.replace('-', " ");
        let mut letters = words.chars();
        match letters.next() {
            Some(first) => first.to_uppercase().chain(letters).collect(),
            None => words,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RunId(pub String);

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduleList {
    pub schedules: Vec<Schedule>,
    pub not_trusted: Vec<SchedulesToReview>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Schedule {
    pub id: ScheduleId,
    pub path: PathBuf,
    pub content: ScheduleContent,
    pub folder: PathBuf,
    pub on: bool,
    pub next: Option<String>,
    pub last_runs: Vec<ScheduleRun>,
}

impl Schedule {
    pub fn fields(&self) -> Option<&ScheduleFields> {
        match &self.content {
            ScheduleContent::Fields(fields) => Some(fields),
            ScheduleContent::Error(_) => None,
        }
    }

    pub fn newest_run(&self) -> Option<&ScheduleRun> {
        self.last_runs.first()
    }

    pub fn is_running(&self) -> bool {
        self.last_runs
            .iter()
            .any(|run| run.outcome == RunOutcome::Running)
    }

    pub fn has_a_new_failure(&self) -> bool {
        self.newest_run()
            .is_some_and(|run| run.outcome.has_failed() && !run.seen)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScheduleContent {
    Fields(ScheduleFields),
    Error(FileError),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduleFields {
    pub run: String,
    pub cron: String,
    pub when: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SchedulesToReview {
    pub repo: RepoId,
    pub folder: PathBuf,
    pub count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduleRun {
    pub id: RunId,
    pub cause: RunCause,
    pub started: String,
    pub command: String,
    pub folder: PathBuf,
    pub outcome: RunOutcome,
    pub took_ms: Option<u64>,
    #[serde(default)]
    pub lost_output: bool,
    #[serde(default)]
    pub seen: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "by", rename_all = "snake_case")]
pub enum RunCause {
    You,
    Timer { due: String, late: Option<Late> },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Late {
    Asleep,
    NotRunning,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum RunOutcome {
    Running,
    Exited { code: i32 },
    Failed { message: String },
    Stopped,
    Skipped { still_runs: String },
}

impl RunOutcome {
    pub fn has_failed(&self) -> bool {
        match self {
            RunOutcome::Exited { code } => *code != 0,
            RunOutcome::Failed { .. } => true,
            RunOutcome::Running | RunOutcome::Stopped | RunOutcome::Skipped { .. } => false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduleParams {
    pub schedule: ScheduleId,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduleRuns {
    pub runs: Vec<ScheduleRun>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduleRunParams {
    pub schedule: ScheduleId,
    pub run: RunId,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduleLog {
    pub text: String,
    pub earlier_lines: usize,
    pub path: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduleStarted {
    pub run: RunId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduleSetOnParams {
    pub schedule: ScheduleId,
    pub on: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadCronParams {
    pub cron: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CronRead {
    Runs { when: String, next: String },
    Wrong { message: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduleAddParams {
    pub name: String,
    pub run: String,
    pub cron: String,
    pub place: SchedulePlace,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SchedulePlace {
    You { folder: Option<String> },
    Repo { folder: PathBuf },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduleAdded {
    pub schedule: ScheduleId,
}

impl Client {
    pub fn list_schedules(&self) -> Result<ScheduleList, CallError> {
        self.call(method::SCHEDULE_LIST, None)
    }

    pub fn list_schedule_runs(&self, params: &ScheduleParams) -> Result<ScheduleRuns, CallError> {
        self.call_with(method::SCHEDULE_RUNS, params)
    }

    pub fn read_schedule_log(&self, params: &ScheduleRunParams) -> Result<ScheduleLog, CallError> {
        self.call_with(method::SCHEDULE_LOG, params)
    }

    pub fn saw_schedule_run(&self, params: &ScheduleRunParams) -> Result<Empty, CallError> {
        self.call_as_app(method::SCHEDULE_SAW_RUN, params)
    }

    pub fn run_schedule_now(&self, params: &ScheduleParams) -> Result<ScheduleStarted, CallError> {
        self.call_as_app(method::SCHEDULE_RUN_NOW, params)
    }

    pub fn stop_schedule(&self, params: &ScheduleParams) -> Result<Empty, CallError> {
        self.call_with(method::SCHEDULE_STOP, params)
    }

    pub fn set_schedule_on(&self, params: &ScheduleSetOnParams) -> Result<Empty, CallError> {
        self.call_as_app(method::SCHEDULE_SET_ON, params)
    }

    pub fn read_cron(&self, params: &ReadCronParams) -> Result<CronRead, CallError> {
        self.call_with(method::SCHEDULE_READ_CRON, params)
    }

    pub fn add_schedule(&self, params: &ScheduleAddParams) -> Result<ScheduleAdded, CallError> {
        self.call_as_app(method::SCHEDULE_ADD, params)
    }

    pub fn delete_schedule(&self, params: &ScheduleParams) -> Result<Empty, CallError> {
        self.call_as_app(method::SCHEDULE_DELETE, params)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_title_comes_from_the_name() {
        let schedule = ScheduleId {
            repo: None,
            name: "weekly-stale-branches".to_string(),
        };
        assert_eq!(schedule.shown_name(), "Weekly stale branches");
    }

    #[test]
    fn only_a_run_that_ended_badly_has_failed() {
        let failed = RunOutcome::Failed {
            message: "no folder ~/repos/infra".to_string(),
        };
        let skipped = RunOutcome::Skipped {
            still_runs: "2026-12-14T06:00:00Z".to_string(),
        };
        assert!(RunOutcome::Exited { code: 1 }.has_failed());
        assert!(failed.has_failed());
        for fine in [
            RunOutcome::Exited { code: 0 },
            RunOutcome::Running,
            RunOutcome::Stopped,
            skipped,
        ] {
            assert!(!fine.has_failed(), "{fine:?}");
        }
    }
}
