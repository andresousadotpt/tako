use std::path::Path;

use serde::Deserialize;
use serde::de::{DeserializeOwned, IgnoredAny};
use serde_json::{Map, Value};
use tako_protocol::loop_file::{BackTo, LoopEntry, LoopFields, LoopLearning, LoopStage, StageRuns};
use tako_protocol::model::ModelSetting;
use tako_protocol::storage::FileError;
use tako_protocol::task::Intent;

use super::fields::{Fields, MODEL_FIELDS, one_of, unknown_field};
use super::folder::Kind;
use super::name;

pub mod edit;

pub const LOOPS: Kind<Loop> = Kind {
    folder: "loops",
    extensions: &["yaml"],
    parse,
};
pub const STAGES_TAKO_RUNS: [&str; 3] = [PREDICT, "compare", "keep"];
pub const STAGES_OF_A_LEARNING_SESSION: [&str; 5] = ["pretest", "trace", "explain", "due", "close"];
const PREDICT: &str = "predict";

const FIELDS: [&str; 6] = [
    "name",
    "shown_name",
    "intent",
    "learning",
    "model",
    "stages",
];
const STAGE_FIELDS: [&str; 6] = ["stage", "arms", "prompt", "per", "model", "on_fail"];
const GATE_FIELDS: [&str; 2] = ["gate", "text"];
const ON_FAIL_FIELDS: [&str; 2] = ["back_to", "max"];
const INTENTS: [&str; 7] = [
    "feature", "debug", "research", "learning", "explore", "refactor", "urgent",
];
const LEARNING: [&str; 3] = ["auto", "full", "none"];
const MOST_TIMES_BACK: u64 = 5;
const MOST_TEXT_CHARS: usize = 120;

#[derive(Debug, Clone, PartialEq)]
pub struct Loop {
    pub name: String,
    pub fields: LoopFields,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct LoopYaml {
    name: String,
    shown_name: Option<String>,
    intent: Option<Intent>,
    #[serde(default)]
    learning: LoopLearning,
    model: Option<ModelSetting>,
    #[serde(rename = "stages")]
    _stages: IgnoredAny,
}

struct Wrong {
    field: String,
    message: String,
}

type Entry = Map<String, Value>;

pub fn parse(path: &Path, text: &str) -> Result<Loop, FileError> {
    let fields = Fields::of_yaml(path, text);
    let values = fields.check_names(&FIELDS, "a loop file")?;
    fields.check_has_name(&values, "loop")?;
    let entries = read_entries(&fields, values.get("stages"))?;
    check_word(&fields, &values, "intent", &INTENTS)?;
    check_word(&fields, &values, "learning", &LEARNING)?;
    fields.check_block(&values, "model", &MODEL_FIELDS, "a model setting")?;
    let head: LoopYaml = fields.parse()?;
    name::check_matches_file(&head.name, path)
        .map_err(|message| fields.error_at(None, "name", message))?;
    if let Some(shown_name) = &head.shown_name {
        name::check_shown(shown_name)
            .map_err(|message| fields.error_at(None, "shown_name", message))?;
    }
    Ok(Loop {
        name: head.name,
        fields: LoopFields {
            shown_name: head.shown_name,
            intent: head.intent,
            learning: head.learning,
            model: head.model,
            entries,
        },
    })
}

fn check_word(
    fields: &Fields,
    values: &Entry,
    field: &str,
    words: &[&str],
) -> Result<(), FileError> {
    match values.get(field) {
        None => Ok(()),
        Some(Value::String(word)) if words.contains(&word.as_str()) => Ok(()),
        Some(other) => {
            let message = format!("{other} doesn't fit {field}. Use {}.", one_of(words));
            Err(fields.error_at(None, field, message))
        }
    }
}

fn read_entries(fields: &Fields, stages: Option<&Value>) -> Result<Vec<LoopEntry>, FileError> {
    let entries = match stages {
        Some(Value::Array(entries)) if !entries.is_empty() => entries,
        _ => {
            let message = "The loop needs stages: a list with one stage or more.".to_string();
            return Err(fields.error_at(None, "stages", message));
        }
    };
    let mut read: Vec<LoopEntry> = Vec::new();
    for (index, entry) in entries.iter().enumerate() {
        let entry = read_entry(entry, &read)
            .map_err(|wrong| fields.error_in_item("stages", index, &wrong.field, wrong.message))?;
        read.push(entry);
    }
    Ok(read)
}

fn read_entry(entry: &Value, before: &[LoopEntry]) -> Result<LoopEntry, Wrong> {
    let Value::Object(entry) = entry else {
        return Err(wrong(
            "",
            format!("{entry} isn't an entry. Write it like - stage: read."),
        ));
    };
    match (entry.contains_key("stage"), entry.contains_key("gate")) {
        (true, false) => read_stage(entry, before).map(LoopEntry::Stage),
        (false, true) => read_gate(entry),
        (true, true) => Err(wrong(
            "gate",
            "An entry is a stage or a gate, not both. Make two entries.",
        )),
        (false, false) => {
            check_names(entry, &STAGE_FIELDS, "a stage")?;
            Err(wrong("", "The entry needs a stage or a gate."))
        }
    }
}

fn read_gate(entry: &Entry) -> Result<LoopEntry, Wrong> {
    check_names(entry, &GATE_FIELDS, "a gate")?;
    let text = entry
        .get("text")
        .map(|text| line(text, "text"))
        .transpose()?;
    match entry["gate"].as_str() {
        Some("check") => Ok(LoopEntry::CheckGate { text }),
        Some("plan") if text.is_none() => Ok(LoopEntry::PlanGate),
        Some("plan") => Err(wrong("text", "Only a check gate takes a text.")),
        _ => Err(wrong(
            "gate",
            format!("{} isn't a gate. Use plan or check.", entry["gate"]),
        )),
    }
}

fn line(text: &Value, field: &str) -> Result<String, Wrong> {
    let Value::String(text) = text else {
        return Err(wrong(field, format!("{field} must be one line of text.")));
    };
    name::check_line(text, field, MOST_TEXT_CHARS).map_err(|message| wrong(field, message))?;
    Ok(text.clone())
}

fn read_stage(entry: &Entry, before: &[LoopEntry]) -> Result<LoopStage, Wrong> {
    let name = stage_name(&entry["stage"], before)?;
    let has_no_arms = !entry.contains_key("arms");
    if STAGES_TAKO_RUNS.contains(&name.as_str())
        || (has_no_arms && STAGES_OF_A_LEARNING_SESSION.contains(&name.as_str()))
    {
        return stage_tako_runs(entry, name);
    }
    check_names(entry, &STAGE_FIELDS, "a stage")?;
    Ok(LoopStage {
        question: None,
        arms: arms_of(entry, &name)?,
        prompt: entry.get("prompt").map(stage_prompt).transpose()?,
        runs: entry.get("per").map_or(Ok(StageRuns::Once), runs)?,
        model: entry.get("model").map(model).transpose()?,
        on_fail: entry
            .get("on_fail")
            .map(|on_fail| back_to(on_fail, before))
            .transpose()?,
        name,
    })
}

fn stage_name(name: &Value, before: &[LoopEntry]) -> Result<String, Wrong> {
    let Value::String(name) = name else {
        return Err(wrong("stage", "The stage needs a name, like read."));
    };
    name::check(name).map_err(|message| wrong("stage", message))?;
    if names(before).any(|earlier| earlier == name) {
        return Err(wrong(
            "stage",
            format!("Two stages are named {name}. Rename one."),
        ));
    }
    Ok(name.clone())
}

fn names(entries: &[LoopEntry]) -> impl Iterator<Item = &String> {
    entries.iter().filter_map(|entry| match entry {
        LoopEntry::Stage(stage) => Some(&stage.name),
        LoopEntry::PlanGate | LoopEntry::CheckGate { .. } => None,
    })
}

fn stage_tako_runs(entry: &Entry, name: String) -> Result<LoopStage, Wrong> {
    let is_its_own = |field: &str| field == "stage" || (field == "question" && name == PREDICT);
    if let Some(field) = entry.keys().find(|field| !is_its_own(field)) {
        let message = format!("tako runs the {name} stage itself, so it takes no {field}.");
        return Err(wrong(field, message));
    }
    let question = entry.get("question");
    Ok(LoopStage {
        name,
        arms: Vec::new(),
        prompt: None,
        question: question.map(|text| line(text, "question")).transpose()?,
        runs: StageRuns::Once,
        model: None,
        on_fail: None,
    })
}

fn arms_of(entry: &Entry, stage: &str) -> Result<Vec<String>, Wrong> {
    let arms: Vec<String> = match entry.get("arms") {
        None => Vec::new(),
        Some(arms) => value_of(arms)
            .ok_or_else(|| wrong("arms", "arms must be a list of names, like [reader]."))?,
    };
    if arms.is_empty() {
        return Err(wrong(
            "arms",
            format!("The {stage} stage needs arms, like arms: [reader]."),
        ));
    }
    for (index, arm) in arms.iter().enumerate() {
        name::check(arm).map_err(|message| wrong("arms", message))?;
        if arms[..index].contains(arm) {
            return Err(wrong("arms", format!("{arm} is in this stage twice.")));
        }
    }
    Ok(arms)
}

fn stage_prompt(prompt: &Value) -> Result<String, Wrong> {
    match prompt.as_str().map(str::trim) {
        Some(text) if !text.is_empty() => Ok(text.to_string()),
        _ => Err(wrong(
            "prompt",
            "prompt must be text that says what the arms do in this stage.",
        )),
    }
}

fn runs(per: &Value) -> Result<StageRuns, Wrong> {
    match per.as_str() {
        Some("repo") => Ok(StageRuns::PerRepo),
        Some("step") => Ok(StageRuns::PerStep),
        _ => Err(wrong(
            "per",
            format!("{per} doesn't fit per. Use repo or step."),
        )),
    }
}

fn model(model: &Value) -> Result<ModelSetting, Wrong> {
    let Value::Object(block) = model else {
        let message = format!("model must be a block with {}.", one_of(&MODEL_FIELDS));
        return Err(wrong("model", message));
    };
    check_names(block, &MODEL_FIELDS, "a model setting")?;
    value_of(model).ok_or_else(|| {
        let message = format!("{} must be text.", one_of(&MODEL_FIELDS));
        wrong("model", message)
    })
}

fn back_to(on_fail: &Value, before: &[LoopEntry]) -> Result<BackTo, Wrong> {
    let Value::Object(block) = on_fail else {
        return Err(wrong(
            "on_fail",
            "on_fail must be a block with back_to and max.",
        ));
    };
    check_names(block, &ON_FAIL_FIELDS, "on_fail")?;
    let stage = match block.get("back_to").and_then(Value::as_str) {
        Some(stage) => stage.to_string(),
        None => return Err(wrong("on_fail", "on_fail needs back_to, like write.")),
    };
    let goes_to_arms = before
        .iter()
        .any(|entry| matches!(entry, LoopEntry::Stage(earlier) if earlier.name == stage && !earlier.arms.is_empty()));
    if !goes_to_arms {
        return Err(wrong(
            "back_to",
            format!("No earlier stage with arms is named {stage}."),
        ));
    }
    let most_times = block
        .get("max")
        .and_then(Value::as_u64)
        .filter(|times| (1..=MOST_TIMES_BACK).contains(times))
        .ok_or_else(|| {
            let message = format!("max says how many times: 1 to {MOST_TIMES_BACK}.");
            wrong(
                if block.contains_key("max") {
                    "max"
                } else {
                    "on_fail"
                },
                message,
            )
        })?;
    Ok(BackTo {
        stage,
        most_times: most_times as u8,
    })
}

fn check_names(entry: &Entry, known: &[&str], in_a: &str) -> Result<(), Wrong> {
    match entry.keys().find(|field| !known.contains(&field.as_str())) {
        None => Ok(()),
        Some(field) => Err(wrong(field, unknown_field(field, known, in_a))),
    }
}

fn value_of<T: DeserializeOwned>(value: &Value) -> Option<T> {
    serde_json::from_value(value.clone()).ok()
}

fn wrong(field: &str, message: impl Into<String>) -> Wrong {
    Wrong {
        field: field.to_string(),
        message: message.into(),
    }
}

#[cfg(test)]
mod tests;
