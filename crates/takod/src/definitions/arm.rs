use std::collections::BTreeSet;
use std::path::Path;

use globset::Glob;
use serde::Deserialize;
use serde_json::{Map, Value};
use tako_protocol::arm_file::{ArmFields, ArmTool};
use tako_protocol::model::ModelSetting;
use tako_protocol::rule::RuleScope;
use tako_protocol::storage::FileError;

use super::fields::Fields;
use super::folder::Kind;
use super::name;
use crate::rules::scope::{self, Source};
use crate::yaml::{self, file_error};

pub const ARMS: Kind<Arm> = Kind {
    folder: "arms",
    extensions: &["yaml", MARKDOWN],
    parse,
};

const MARKDOWN: &str = "md";
const AN_ARM_FILE: &str = "an arm file";
const MOST_NAME_CHARS: usize = 40;
const STAGES_TAKO_RUNS: [&str; 3] = ["predict", "compare", "keep"];
const DEFAULT_TOOLS: [ArmTool; 1] = [ArmTool::Read];

const FIELDS: [&str; 10] = [
    "name",
    "shown_name",
    "tools",
    "permissions",
    "model",
    "replaces",
    "stage",
    "when",
    "output",
    "prompt",
];
const MODEL_FIELDS: [&str; 3] = ["agent", "name", "effort"];
const WHEN_FIELDS: [&str; 1] = ["changes"];

#[derive(Debug, Clone, PartialEq)]
pub struct Arm {
    pub name: String,
    pub shown_name: Option<String>,
    pub tools: BTreeSet<ArmTool>,
    pub permissions: Value,
    pub model: Option<ModelSetting>,
    pub replaces: Option<String>,
    pub stage: Option<String>,
    pub changes: Vec<String>,
    pub output: Option<Output>,
    pub prompt: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Output {
    Plan,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ArmYaml {
    name: String,
    shown_name: Option<String>,
    tools: Option<BTreeSet<ArmTool>>,
    #[serde(default)]
    permissions: Value,
    model: Option<ModelSetting>,
    replaces: Option<String>,
    stage: Option<String>,
    when: Option<When>,
    output: Option<Output>,
    prompt: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct When {
    changes: Vec<String>,
}

struct WrongField {
    field: &'static str,
    message: String,
}

impl Arm {
    pub fn fields(&self) -> ArmFields {
        ArmFields {
            shown_name: self.shown_name.clone(),
            tools: self.tools.iter().copied().collect(),
            model: self.model.clone(),
            replaces: self.replaces.clone(),
            stage: self.stage.clone(),
            changes: self.changes.clone(),
            writes_plan: self.output == Some(Output::Plan),
        }
    }
}

pub fn parse(path: &Path, text: &str) -> Result<Arm, FileError> {
    if path
        .extension()
        .is_some_and(|extension| extension == MARKDOWN)
    {
        parse_markdown(path, text)
    } else {
        parse_yaml(path, text)
    }
}

fn parse_yaml(path: &Path, text: &str) -> Result<Arm, FileError> {
    let fields = Fields::of_yaml(path, text);
    let mut arm = read_fields(path, &fields)?;
    let prompt = arm.prompt.take();
    let prompt = prompt.filter(|prompt| !prompt.trim().is_empty());
    let prompt = prompt.ok_or_else(|| {
        fields.error_at(
            None,
            "prompt",
            "The arm needs a prompt that says what it does.".to_string(),
        )
    })?;
    Ok(arm_of(arm, &prompt))
}

fn parse_markdown(path: &Path, text: &str) -> Result<Arm, FileError> {
    let split =
        yaml::split_frontmatter(text).map_err(|error| file_error(path, error.to_string()))?;
    let Some(frontmatter) = split.yaml else {
        return Err(file_error(
            path,
            "The file has no frontmatter. Start it with a --- line, name: my-name, and a --- line.",
        ));
    };
    let fields = Fields::of_frontmatter(path, frontmatter);
    let arm = read_fields(path, &fields)?;
    if arm.prompt.is_some() {
        return Err(fields.error_at(
            None,
            "prompt",
            "In a .md file, the text under the frontmatter is the prompt. Remove this field."
                .to_string(),
        ));
    }
    if split.body.trim().is_empty() {
        return Err(file_error(
            path,
            "The arm needs a prompt that says what it does. Write it under the frontmatter.",
        ));
    }
    Ok(arm_of(arm, split.body))
}

fn arm_of(arm: ArmYaml, prompt: &str) -> Arm {
    Arm {
        name: arm.name,
        shown_name: arm.shown_name,
        tools: arm.tools.unwrap_or_else(|| BTreeSet::from(DEFAULT_TOOLS)),
        permissions: arm.permissions,
        model: arm.model,
        replaces: arm.replaces,
        stage: arm.stage,
        changes: arm.when.map(|when| when.changes).unwrap_or_default(),
        output: arm.output,
        prompt: prompt.trim().to_string(),
    }
}

fn read_fields(path: &Path, fields: &Fields) -> Result<ArmYaml, FileError> {
    let values = fields.check_names(&FIELDS, AN_ARM_FILE)?;
    check_shapes(path, fields, &values)?;
    let arm: ArmYaml = fields.parse()?;
    check_values(path, &arm).map_err(|wrong| fields.error_at(None, wrong.field, wrong.message))?;
    check_permissions(fields, path, &arm.permissions)?;
    Ok(arm)
}

fn check_shapes(
    path: &Path,
    fields: &Fields,
    values: &Map<String, Value>,
) -> Result<(), FileError> {
    if !values.contains_key("name") {
        let name = name::of_file(path);
        let message = format!("The arm needs a name, like name: {name}.");
        return Err(file_error(path, message));
    }
    if let Some(tools) = values.get("tools") {
        check_tools(tools).map_err(|message| fields.error_at(None, "tools", message))?;
    }
    check_block(fields, values, "model", &MODEL_FIELDS, "a model setting")?;
    check_block(fields, values, "when", &WHEN_FIELDS, "when")
}

fn check_tools(tools: &Value) -> Result<(), String> {
    let Value::Array(tools) = tools else {
        return Err("tools must be a list, like [read, run].".to_string());
    };
    let is_tool = |tool: &Value| serde_json::from_value::<ArmTool>(tool.clone()).is_ok();
    match tools.iter().find(|tool| !is_tool(tool)) {
        None => Ok(()),
        Some(other) => Err(format!(
            "{other} isn't a tool. Use read, edit, run, fetch, or mcp."
        )),
    }
}

fn check_block(
    fields: &Fields,
    values: &Map<String, Value>,
    name: &str,
    known: &[&str],
    in_a: &str,
) -> Result<(), FileError> {
    match values.get(name) {
        None => Ok(()),
        Some(Value::Object(block)) => fields.check_names_in(block, Some(name), known, in_a),
        Some(_) => {
            let message = format!("{name} must be a block with {}.", one_of(known));
            Err(fields.error_at(None, name, message))
        }
    }
}

fn one_of(words: &[&str]) -> String {
    match words {
        [rest @ .., last] if !rest.is_empty() => format!("{}, or {last}", rest.join(", ")),
        _ => words.concat(),
    }
}

fn check_values(path: &Path, arm: &ArmYaml) -> Result<(), WrongField> {
    let wrong = |field| move |message| WrongField { field, message };
    name::check_matches_file(&arm.name, path).map_err(wrong("name"))?;
    if let Some(shown_name) = &arm.shown_name {
        check_shown_name(shown_name).map_err(wrong("shown_name"))?;
    }
    if let Some(replaces) = &arm.replaces {
        check_replaces(&arm.name, replaces).map_err(wrong("replaces"))?;
    }
    if let Some(stage) = &arm.stage {
        check_stage(stage).map_err(wrong("stage"))?;
    }
    if let Some(when) = &arm.when {
        check_changes(&when.changes).map_err(wrong("when"))?;
    }
    Ok(())
}

fn check_shown_name(shown_name: &str) -> Result<(), String> {
    if shown_name.trim().is_empty() {
        return Err("shown_name is empty. Write a name, or remove the field.".to_string());
    }
    if shown_name.chars().count() > MOST_NAME_CHARS {
        return Err(format!(
            "shown_name is over {MOST_NAME_CHARS} characters. Make it shorter."
        ));
    }
    if tako_terminal::visible(shown_name) != shown_name || shown_name.contains('\n') {
        return Err("shown_name has a character that you can't see. Remove it.".to_string());
    }
    Ok(())
}

fn check_replaces(own_name: &str, replaces: &str) -> Result<(), String> {
    name::check(replaces)?;
    if replaces == own_name {
        return Err(
            "An arm can't replace itself. A file with the same name already wins.".to_string(),
        );
    }
    Ok(())
}

fn check_stage(stage: &str) -> Result<(), String> {
    name::check(stage)?;
    if STAGES_TAKO_RUNS.contains(&stage) {
        return Err(format!(
            "tako runs the {stage} stage itself, so no arm can join it."
        ));
    }
    Ok(())
}

fn check_changes(changes: &[String]) -> Result<(), String> {
    if changes.is_empty() {
        return Err("changes needs a file pattern, like migrations/**.".to_string());
    }
    changes.iter().try_for_each(|pattern| {
        Glob::new(pattern)
            .map(|_| ())
            .map_err(|error| format!("{pattern:?} isn't a file pattern: {}.", error.kind()))
    })
}

fn check_permissions(fields: &Fields, path: &Path, lists: &Value) -> Result<(), FileError> {
    let source = Source {
        scope: RuleScope::Repo,
        file: Some(path.to_path_buf()),
        lists: lists.clone(),
    };
    let merged = scope::merge(&[source]);
    match merged.broken.first() {
        None => Ok(()),
        Some(broken) if broken.text.is_empty() => {
            Err(fields.error_at(None, "permissions", broken.message.clone()))
        }
        Some(broken) => {
            let message = format!("{}: {}", broken.text, broken.message);
            Err(fields.error_at_text(&broken.text, message))
        }
    }
}

#[cfg(test)]
mod tests;
