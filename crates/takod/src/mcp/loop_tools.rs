use std::borrow::Cow;
use std::sync::Arc;

use rmcp::model::{JsonObject, Tool};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tako_protocol::arm::ArmId;
use tako_protocol::storage::RepoId;
use tako_protocol::task::{Author, Step, StepId, StepSize, StepState};
use tako_redact::redact;

use super::blank::Leaves;
use super::tools::schema_object;
use super::{blank, evidence, map};
use crate::daemon::Daemon;
use crate::loops::record::{RunArm, StageResult, TaskRun};
use crate::tasks::{self, TakesSteps};
use crate::{learning, learning_session};

pub const STEP_ADD: &str = "step_add";
pub const RESULT_SET: &str = "result_set";
pub const CONCEPT_TAG: &str = "concept_tag";
pub const QUESTION_ASK: &str = "question_ask";
pub const GUESS_JUDGE: &str = "guess_judge";
pub const ANSWER_CHECK: &str = "answer_check";
pub const EVIDENCE_ADD: &str = "evidence_add";
pub const BLANK_LEAVE: &str = "blank_leave";
pub const ITEM_ADD: &str = "item_add";
pub const PRETEST_ASK: &str = "pretest_ask";
pub const MAP_SET: &str = "map_set";
pub const LOOP_TOOLS: [&str; 11] = [
    STEP_ADD,
    RESULT_SET,
    CONCEPT_TAG,
    QUESTION_ASK,
    GUESS_JUDGE,
    ANSWER_CHECK,
    EVIDENCE_ADD,
    BLANK_LEAVE,
    ITEM_ADD,
    PRETEST_ASK,
    MAP_SET,
];

const STEP_ADD_ABOUT: &str = "Add one step to the plan of this task. Call it once for each step, in the order they must happen. The user sees each step at once.";
const RESULT_SET_ABOUT: &str = "Say if the work you checked passed. When it didn't, say what is wrong and where, so the arm before you can fix it.";
const NO_SOURCE_ABOUT: &str = "Only when no code and no page shows the idea: set passed to false, and say in why where you looked. The user then picks another topic.";
pub(super) const NOT_YOURS: &str = "This tool isn't for your part of the loop.";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct StepArgs {
    text: String,
    repo: Option<String>,
    size: Option<StepSize>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ResultArgs {
    passed: bool,
    #[serde(default)]
    why: String,
}

pub fn list(daemon: &Daemon, arm: &ArmId) -> Vec<Tool> {
    let Some((run, own)) = part_of(daemon, arm) else {
        return Vec::new();
    };
    let step_add = own.writes_the_plan.then(|| step_add_tool(&run));
    let result_set = if run.finds_the_idea(&own.stage) {
        Some(result_set_tool(NO_SOURCE_ABOUT))
    } else {
        let says = run.says_if_it_passed(&own);
        says.then(|| result_set_tool(RESULT_SET_ABOUT))
    };
    let evidence_add = learning::adds_evidence(&run, &own).then(evidence::tool);
    let blank_leave = learning::may_leave_a_part(daemon, &run, &own).then(|| {
        let leaves = match learning_session::form_for(&run, own.may_edit) {
            Some(form) => Leaves::APartOfALesson(form),
            None if learning::leaves_only_a_line(daemon, &run) => Leaves::OneLine,
            None => Leaves::AWholePart,
        };
        blank::tool(leaves)
    });
    let tools = step_add.into_iter().chain(result_set);
    let map_set = map::is_open_to(&run, &own).then(|| map::tool(&run));
    tools
        .chain(evidence_add)
        .chain(blank_leave)
        .chain(map_set)
        .collect()
}

pub fn add_step(daemon: &Daemon, arm: &ArmId, arguments: Value) -> Result<String, String> {
    let args: StepArgs = read(arguments, STEP_ADD)?;
    let (run, own) = part_of(daemon, arm)
        .filter(|(_, own)| own.writes_the_plan)
        .ok_or(NOT_YOURS)?;
    let text = args.text.trim();
    if text.is_empty() {
        return Err("A step needs a text.".to_string());
    }
    let by = Author {
        name: own.shown_name,
        arm: arm.clone(),
    };
    let step = Step {
        step: StepId(String::new()),
        text: text.to_string(),
        repo: args
            .repo
            .map(|named| repo_named(&run, &named))
            .transpose()?,
        size: args.size,
        state: StepState::Waiting,
        changed: None,
    };
    let takes = if run.waits_for_go_somewhere() {
        TakesSteps::UntilYouPressGo
    } else {
        TakesSteps::Always
    };
    if run.plans_again {
        daemon.change_run(&run.session, |run| run.plans_again = false);
        let forgotten = tasks::forget_the_steps(daemon, &run.session, &run.task);
        forgotten.map_err(|error| error.message)?;
    }
    let added = tasks::add_step(daemon, &run.session, &run.task, takes, by, step);
    let id = added.map_err(|error| error.message)?;
    Ok(format!("Added step {}.", id.0))
}

pub fn set_result(daemon: &Daemon, arm: &ArmId, arguments: Value) -> Result<String, String> {
    let args: ResultArgs = read(arguments, RESULT_SET)?;
    let (run, _) = part_of(daemon, arm)
        .filter(|(run, own)| run.says_if_it_passed(own) || run.finds_the_idea(&own.stage))
        .ok_or(NOT_YOURS)?;
    let why = args.why.trim();
    if !args.passed && why.is_empty() {
        return Err("Say in why what is wrong, and where.".to_string());
    }
    let result = StageResult {
        passed: args.passed,
        why: redact(why, &daemon.secret_values()),
    };
    daemon.change_run(&run.session, |run| {
        if let Some(own) = run.arm_mut(arm) {
            own.result = Some(result);
        }
    });
    Ok("Saved. End your turn with your handoff.".to_string())
}

pub(super) fn part_of(daemon: &Daemon, arm: &ArmId) -> Option<(TaskRun, RunArm)> {
    let session = daemon.runs().session_of(arm)?;
    let run = daemon.runs().get(&session)?;
    let own = run.arm(arm)?.clone();
    Some((run, own))
}

pub(super) fn read<T: DeserializeOwned>(arguments: Value, tool: &str) -> Result<T, String> {
    serde_json::from_value(arguments)
        .map_err(|error| format!("The {tool} arguments are wrong: {error}."))
}

pub(super) fn repo_named(run: &TaskRun, named: &str) -> Result<RepoId, String> {
    let repos: Vec<&RepoId> = run.places.iter().map(|(repo, _)| repo).collect();
    let found = repos
        .iter()
        .find(|repo| repo.0 == named || last_part(repo) == named);
    found.map(|repo| (*repo).clone()).ok_or_else(|| {
        let names: Vec<&str> = repos.iter().map(|repo| repo.0.as_str()).collect();
        format!(
            "No repo is named {named}. Use one of: {}.",
            names.join(", ")
        )
    })
}

fn last_part(repo: &RepoId) -> &str {
    repo.0.rsplit('/').next().unwrap_or_default()
}

fn step_add_tool(run: &TaskRun) -> Tool {
    let repos: Vec<&str> = run.places.iter().map(|(repo, _)| repo.0.as_str()).collect();
    tool(
        STEP_ADD,
        STEP_ADD_ABOUT,
        json!({
            "type": "object",
            "properties": {
                "text": { "type": "string", "description": "The step in one line, like: Wrap push() in withRetry()" },
                "repo": { "type": "string", "enum": repos, "description": "The repo the step changes. Leave it out when the step is for every repo" },
                "size": { "type": "string", "enum": ["small", "medium", "large"], "description": "How much work the step is" }
            },
            "required": ["text"]
        }),
    )
}

fn result_set_tool(about: &'static str) -> Tool {
    tool(
        RESULT_SET,
        about,
        json!({
            "type": "object",
            "properties": {
                "passed": { "type": "boolean", "description": "false only when something must be fixed first" },
                "why": { "type": "string", "description": "What is wrong and where. Needed when passed is false" }
            },
            "required": ["passed"]
        }),
    )
}

pub(super) fn tool(name: &'static str, about: impl Into<Cow<'static, str>>, schema: Value) -> Tool {
    let schema: Arc<JsonObject> = schema_object(schema);
    Tool::new(name, about, schema)
}
