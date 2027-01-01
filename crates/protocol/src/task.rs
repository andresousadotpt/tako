use serde::{Deserialize, Serialize};

use crate::arm::ArmId;
use crate::blank::Blank;
use crate::client::{CallError, Client};
use crate::error::RpcError;
use crate::evidence::Evidence;
use crate::explain::ExplainBack;
use crate::guess::Guess;
use crate::learning_session::LearningSession;
use crate::model::{ModelSetting, ModelSource};
use crate::retro::Retro;
use crate::storage::{FileError, RepoId};
use crate::types::{Empty, InvalidParamsData, SessionId};
use crate::{code, method};

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TaskId(pub String);

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct StepId(pub String);

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct CompareId(pub String);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Task {
    pub task: TaskId,
    pub session: SessionId,
    pub prompt: String,
    pub plan: Option<Plan>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guess: Option<Guess>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub evidence: Vec<Evidence>,
    pub compares: Vec<Compare>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub explain: Option<ExplainBack>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retro: Option<Retro>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blank: Option<Blank>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub learning: Option<LearningSession>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<LoopRun>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoopRun {
    pub state: LoopRunState,
    pub stages: Vec<RunStage>,
    pub sent_back: Option<SentBack>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub your_words: Vec<YourWords>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shows_evidence: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub took_seconds: Option<u32>,
    #[serde(default)]
    pub flash_round_seconds: u32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_practice_item: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct YourWords {
    pub to: Vec<String>,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "is")]
pub enum LoopRunState {
    Running,
    WaitsForGo,
    WaitsForYou {
        text: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        write_to: Vec<String>,
    },
    WaitsForYourPart,
    Stopped {
        why: LoopStopped,
    },
    Done,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum LoopStopped {
    ArmFailed {
        name: String,
        error: Option<String>,
    },
    ByYou {
        name: String,
    },
    SaidNoTooOften {
        name: String,
        times: u32,
        why: String,
        back_to: Option<String>,
    },
    TakodCrashed,
    NoSource,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunStage {
    pub kind: RunStageKind,
    pub name: String,
    pub state: RunStageState,
    pub arms: Vec<RunStageArm>,
}

impl Task {
    pub fn has_every_arm_off(&self) -> bool {
        let (Some(plan), Some(run)) = (&self.plan, &self.run) else {
            return false;
        };
        let has_arms_to_come = run
            .stages
            .iter()
            .any(|stage| stage.kind == RunStageKind::Arms && stage.state == RunStageState::Next);
        plan.state == PlanState::Waiting
            && !has_arms_to_come
            && plan.arms.iter().any(|arm| arm.off.is_some())
    }
}

impl LoopRun {
    pub fn name_of(&self, arm: &ArmId) -> Option<&str> {
        let mut arms = self.stages.iter().flat_map(|stage| &stage.arms);
        let listed = arms.find(|listed| listed.arm == *arm)?;
        Some(&listed.name)
    }

    pub fn handed_over_no_decisions(&self, arm: &ArmId) -> bool {
        let mut arms = self.stages.iter().flat_map(|stage| &stage.arms);
        arms.any(|listed| listed.arm == *arm && listed.handed_over_no_decisions)
    }

    pub fn waits_for_you(&self) -> bool {
        matches!(
            self.state,
            LoopRunState::WaitsForYou { .. }
                | LoopRunState::WaitsForYourPart
                | LoopRunState::Stopped { .. }
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunStageKind {
    Arms,
    You,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunStageState {
    Done,
    Now,
    Next,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunStageArm {
    pub arm: ArmId,
    pub name: String,
    pub repo: RepoId,
    pub step: Option<StepId>,
    pub state: RunStageArmState,
    #[serde(default)]
    pub handed_over_no_decisions: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunStageArmState {
    Working,
    Done,
    GaveNoResult,
    SaidNo,
    Failed,
    Stopped,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SentBack {
    pub from: usize,
    pub to: usize,
    pub round: u32,
    pub most_rounds: u32,
    pub name: String,
    pub why: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plan {
    pub state: PlanState,
    pub revision: u32,
    pub by: Option<Author>,
    pub found: Found,
    #[serde(rename = "loop")]
    pub loop_choice: LoopChoice,
    pub arms: Vec<PlanArm>,
    pub steps: Vec<Step>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stakes_went_up: Option<StakesWentUp>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StakesWentUp {
    pub name: String,
    pub path: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FoundPart {
    Intent,
    Area,
    Stakes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlanState {
    Writing,
    Stopped,
    Waiting,
    Approved,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Author {
    pub name: String,
    pub arm: ArmId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Found {
    pub intent: Intent,
    pub area: Option<String>,
    pub known: bool,
    pub stakes: Stakes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Intent {
    Feature,
    Debug,
    Research,
    Learning,
    Explore,
    Refactor,
    Urgent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stakes {
    Low,
    High,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoopChoice {
    pub runs: String,
    pub levels: Vec<LoopLevel>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoopLevel {
    pub from: LoopSource,
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<RepoId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LoopSource {
    Task,
    Session,
    Repo,
    You,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanArm {
    pub stage: String,
    pub arm_file: String,
    pub name: String,
    pub repos: Vec<RepoId>,
    pub swaps: Vec<ArmSwap>,
    pub model: ModelSetting,
    pub model_from: Option<ModelSource>,
    pub off: Option<ArmOff>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArmSwap {
    pub repo: RepoId,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArmOff {
    Session,
    Repos(Vec<RepoId>),
    You,
    NotNeeded,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Step {
    pub step: StepId,
    pub text: String,
    pub repo: Option<RepoId>,
    pub size: Option<StepSize>,
    pub state: StepState,
    pub changed: Option<StepChange>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepSize {
    Small,
    Medium,
    Large,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepState {
    Waiting,
    Running,
    Done,
    Skipped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepChange {
    Added,
    Edited,
    MovedUp,
    MovedDown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Compare {
    pub compare: CompareId,
    pub state: CompareState,
    pub step: Option<StepId>,
    pub by: Author,
    pub question: String,
    pub confidence: Option<Confidence>,
    pub guess: Vec<GuessPart>,
    pub result: Vec<ResultPart>,
    pub why: String,
    pub follow_up: Option<String>,
    pub practice_due: Option<String>,
    pub pins: Vec<Pin>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub not_checked: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub was_found: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompareState {
    Open,
    Closed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Confidence {
    Guessing,
    FairlySure,
    Certain,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuessPart {
    pub text: String,
    pub right: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResultPart {
    pub text: String,
    pub surprise: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pin {
    pub kind: PinKind,
    pub repo: RepoId,
    pub path: String,
    pub side: DiffSide,
    pub line: u32,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PinKind {
    Guess,
    Surprise,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiffSide {
    Old,
    New,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompareOutcome {
    Right,
    Close,
    Surprise,
    Gap,
    NotChecked,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskChanged {
    pub session: SessionId,
    pub task: Task,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskChangePlanParams {
    pub session: SessionId,
    pub task: TaskId,
    pub change: PlanChange,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PlanChange {
    Add {
        text: String,
        repo: Option<RepoId>,
        after: Option<StepId>,
    },
    Edit {
        step: StepId,
        text: String,
        repo: Option<RepoId>,
    },
    Move {
        step: StepId,
        after: Option<StepId>,
    },
    Skip {
        step: StepId,
    },
    Restore {
        step: StepId,
    },
    UseSteps,
    TryAgain,
    Loop {
        name: String,
    },
    Intent {
        intent: Intent,
    },
    Known {
        known: bool,
    },
    Stakes {
        stakes: Stakes,
    },
    AddArm {
        stage: String,
        arm_file: String,
    },
    LeaveOutArm {
        stage: String,
        arm_file: String,
    },
    ArmModel {
        stage: String,
        arm_file: String,
        model: Option<ModelSetting>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoopCantStartData {
    #[serde(rename = "loop")]
    pub loop_choice: LoopChoice,
    pub why: WhyNoLoop,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum WhyNoLoop {
    EveryArmIsOff,
    BrokenFile { error: FileError },
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskStartParams {
    pub session: SessionId,
    pub task: TaskId,
    pub revision: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskGoOnParams {
    pub session: SessionId,
    pub task: TaskId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskCloseCompareParams {
    pub session: SessionId,
    pub task: TaskId,
    pub compare: CompareId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanChangedData {
    pub reason: PlanChangedReason,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlanChangedReason {
    StepStarted,
    ArmStarted,
    Revision,
    State,
}

impl PlanChangedReason {
    fn message(self) -> &'static str {
        match self {
            PlanChangedReason::StepStarted => "This step already started.",
            PlanChangedReason::ArmStarted => "This arm already started.",
            PlanChangedReason::Revision => "The plan changed. Look again, then press Go.",
            PlanChangedReason::State => "This plan doesn't wait for you.",
        }
    }
}

impl StepState {
    pub fn has_started(self) -> bool {
        matches!(self, StepState::Running | StepState::Done)
    }
}

impl Plan {
    pub fn repo_order(&self) -> Vec<RepoId> {
        let mut order: Vec<RepoId> = Vec::new();
        let steps = self
            .steps
            .iter()
            .filter(|step| step.state != StepState::Skipped);
        for repo in steps.filter_map(|step| step.repo.as_ref()) {
            if !order.contains(repo) {
                order.push(repo.clone());
            }
        }
        order
    }
}

impl Compare {
    pub fn is_open(&self) -> bool {
        self.state == CompareState::Open
    }

    pub fn outcome(&self) -> CompareOutcome {
        if self.not_checked {
            CompareOutcome::NotChecked
        } else if self.guess.is_empty() {
            CompareOutcome::Gap
        } else if self.no_part_is_right() {
            CompareOutcome::Surprise
        } else if self.guess.iter().all(|part| part.right) && self.surprises() == 0 {
            CompareOutcome::Right
        } else {
            CompareOutcome::Close
        }
    }

    pub fn surprises(&self) -> usize {
        if self.not_checked {
            return 0;
        }
        let listed = self.result.iter().filter(|part| part.surprise).count();
        if self.no_part_is_right() {
            listed.max(1)
        } else {
            listed
        }
    }

    fn no_part_is_right(&self) -> bool {
        !self.guess.iter().any(|part| part.right)
    }
}

impl RpcError {
    pub fn plan_changed(reason: PlanChangedReason) -> RpcError {
        RpcError::new(code::PLAN_CHANGED, reason.message()).with_data(PlanChangedData { reason })
    }

    pub fn loop_cant_start(message: impl Into<String>, data: LoopCantStartData) -> RpcError {
        RpcError::new(code::LOOP_CANT_START, message).with_data(data)
    }

    pub fn step_needs_text() -> RpcError {
        refused_field("text", "A step needs some text.".to_string())
    }

    pub fn repo_not_in_session(repo: &RepoId) -> RpcError {
        refused_field("repo", format!("The repo {repo} isn't in this session."))
    }

    pub fn step_after_itself() -> RpcError {
        refused_field("after", "A step can't come after itself.".to_string())
    }

    pub fn no_step_left() -> RpcError {
        refused_field(
            "steps",
            "No step is left to run. Restore one, or add a step.".to_string(),
        )
    }
}

fn refused_field(field: &str, message: String) -> RpcError {
    RpcError::new(code::INVALID_PARAMS, message).with_data(InvalidParamsData {
        field: field.to_string(),
    })
}

impl Client {
    pub fn change_plan(
        &self,
        session: &SessionId,
        task: &TaskId,
        change: &PlanChange,
    ) -> Result<Empty, CallError> {
        let params = TaskChangePlanParams {
            session: session.clone(),
            task: task.clone(),
            change: change.clone(),
        };
        self.call_with(method::TASK_CHANGE_PLAN, &params)
    }

    pub fn go_on(
        &self,
        session: &SessionId,
        task: &TaskId,
        words: Option<String>,
    ) -> Result<Empty, CallError> {
        let params = TaskGoOnParams {
            session: session.clone(),
            task: task.clone(),
            words,
        };
        self.call_with(method::TASK_GO_ON, &params)
    }

    pub fn start_task(
        &self,
        session: &SessionId,
        task: &TaskId,
        revision: u32,
    ) -> Result<Empty, CallError> {
        let params = TaskStartParams {
            session: session.clone(),
            task: task.clone(),
            revision,
        };
        self.call_with(method::TASK_START, &params)
    }

    pub fn close_compare(
        &self,
        session: &SessionId,
        task: &TaskId,
        compare: &CompareId,
    ) -> Result<Empty, CallError> {
        let params = TaskCloseCompareParams {
            session: session.clone(),
            task: task.clone(),
            compare: compare.clone(),
        };
        self.call_with(method::TASK_CLOSE_COMPARE, &params)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn compare(guess: &[(&str, bool)], result: &[(&str, bool)]) -> Compare {
        Compare {
            compare: CompareId("c1".to_string()),
            state: CompareState::Open,
            step: None,
            by: Author {
                name: "Writer".to_string(),
                arm: ArmId("writer-1".to_string()),
            },
            question: "Which files will this touch?".to_string(),
            confidence: None,
            guess: guess
                .iter()
                .map(|(text, right)| GuessPart {
                    text: text.to_string(),
                    right: *right,
                })
                .collect(),
            result: result
                .iter()
                .map(|(text, surprise)| ResultPart {
                    text: text.to_string(),
                    surprise: *surprise,
                })
                .collect(),
            why: String::new(),
            follow_up: None,
            practice_due: None,
            pins: Vec::new(),
            not_checked: false,
            was_found: false,
        }
    }

    #[test]
    fn a_pick_is_right_close_or_a_surprise() {
        let right = compare(&[("Only in push()", true)], &[("push()", false)]);
        assert_eq!(right.outcome(), CompareOutcome::Right);
        assert_eq!(right.surprises(), 0);
        let close = compare(
            &[("Only in push()", true)],
            &[("push()", false), ("a key per batch", true)],
        );
        assert_eq!(close.outcome(), CompareOutcome::Close);
        assert_eq!(close.surprises(), 1);
        let wrong = compare(&[("In the queue worker", false)], &[("push()", false)]);
        assert_eq!(wrong.outcome(), CompareOutcome::Surprise);
        assert_eq!(wrong.surprises(), 1);
    }

    #[test]
    fn a_list_of_files_with_a_miss_is_close_and_counts_each_surprise() {
        let files = compare(
            &[("client.ts", true), ("net.ts", true)],
            &[
                ("client.ts", false),
                ("net.ts", false),
                ("queue.ts", true),
                ("SyncBanner.tsx", true),
            ],
        );
        assert_eq!(files.outcome(), CompareOutcome::Close);
        assert_eq!(files.surprises(), 2);
    }

    #[test]
    fn a_half_right_guess_is_close_with_no_surprise() {
        let half = compare(
            &[("The token expires", true), ("in the cache", false)],
            &[("The token expires in the header", false)],
        );
        assert_eq!(half.outcome(), CompareOutcome::Close);
        assert_eq!(half.surprises(), 0);
    }

    #[test]
    fn no_guess_is_a_gap() {
        let gap = compare(&[], &[("push()", true)]);
        assert_eq!(gap.outcome(), CompareOutcome::Gap);
    }

    fn step(repo: Option<&str>, state: StepState) -> Step {
        Step {
            step: StepId("s1".to_string()),
            text: "Wrap push()".to_string(),
            repo: repo.map(|repo| RepoId(repo.to_string())),
            size: None,
            state,
            changed: None,
        }
    }

    #[test]
    fn repo_order_leaves_out_skipped_and_all_steps() {
        let plan = Plan {
            state: PlanState::Waiting,
            revision: 1,
            by: None,
            found: Found {
                intent: Intent::Feature,
                area: None,
                known: false,
                stakes: Stakes::Low,
            },
            loop_choice: LoopChoice {
                runs: "feature".to_string(),
                levels: Vec::new(),
            },
            arms: Vec::new(),
            steps: vec![
                step(Some("api"), StepState::Skipped),
                step(None, StepState::Waiting),
                step(Some("web"), StepState::Done),
                step(Some("sync"), StepState::Waiting),
                step(Some("web"), StepState::Waiting),
            ],
            stakes_went_up: None,
        };
        let order: Vec<String> = plan.repo_order().into_iter().map(|repo| repo.0).collect();
        assert_eq!(order, ["web", "sync"]);
    }
}
