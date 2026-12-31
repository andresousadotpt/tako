use std::path::Path;

use tako_protocol::loop_change::LoopChange;
use tako_protocol::loop_file::{BackTo, LoopEntry, LoopFields, LoopStage, StageRuns};
use tako_protocol::model::ModelSetting;
use tako_protocol::storage::FileError;

use self::lines::{FieldValue, Lines};
use super::parse;

mod brackets;
mod lines;

#[derive(Debug, Clone, PartialEq)]
pub enum CantChange {
    HasAMistake(FileError),
    NoSuchEntry,
    ReadsBackWrong,
}

pub fn first_and_last_lines(text: &str) -> Vec<(u64, u64)> {
    let entries = Lines::of(text).entries();
    entries
        .iter()
        .map(|entry| (entry.start as u64 + 1, entry.end as u64))
        .collect()
}

pub fn changed(path: &Path, text: &str, change: &LoopChange) -> Result<String, CantChange> {
    let before = parse(path, text).map_err(CantChange::HasAMistake)?.fields;
    let wanted = change.applied_to(&before).ok_or(CantChange::NoSuchEntry)?;
    if wanted == before {
        return Ok(text.to_string());
    }
    let is_wanted = |text: &String| {
        parse(path, text)
            .map(|read| read.fields == wanted)
            .map_err(CantChange::HasAMistake)
    };
    let start = match change {
        LoopChange::Model { .. } => Lines::of(text),
        _ => with_each_stage_in_a_block(path, text, &before),
    };
    let mut lines = start.clone();
    match change {
        LoopChange::Model { model } => {
            lines.set_above_the_stages("model", model.as_ref().map(model_block))
        }
        LoopChange::Add { at, entry } => lines.add_entry(*at, &fields_of(entry)),
        LoopChange::Remove { at } => {
            lines.remove_entry(*at);
        }
        LoopChange::Move { from, to } => lines.move_entry(*from, *to),
        LoopChange::Set { at, entry } => {
            for (name, value) in all_fields_of(entry) {
                let was = all_fields_of(&before.entries[*at]);
                if !was.contains(&(name, value.clone())) {
                    lines.set_in_entry(*at, name, value);
                }
            }
        }
    }
    if is_wanted(&lines.text()) == Ok(true) {
        return Ok(lines.text());
    }
    if let LoopChange::Set { at, entry } = change {
        lines = start;
        lines.write_entry_again(*at, &fields_of(entry));
    }
    match is_wanted(&lines.text())? {
        true => Ok(lines.text()),
        false => Err(CantChange::ReadsBackWrong),
    }
}

pub fn changed_in_order(
    path: &Path,
    text: &str,
    changes: &[LoopChange],
) -> Result<String, CantChange> {
    let mut changes = changes.iter();
    changes.try_fold(text.to_string(), |text, change| {
        changed(path, &text, change)
    })
}

fn with_each_stage_in_a_block(path: &Path, text: &str, before: &LoopFields) -> Lines {
    let as_written = Lines::of(text);
    let entries: Vec<_> = before.entries.iter().map(fields_of).collect();
    let reads_the_same =
        |lines: &Lines| parse(path, &lines.text()).is_ok_and(|read| read.fields == *before);
    as_written
        .with_the_list_in_a_block(&entries)
        .filter(reads_the_same)
        .unwrap_or(as_written)
}

fn fields_of(entry: &LoopEntry) -> Vec<(&'static str, FieldValue)> {
    all_fields_of(entry)
        .into_iter()
        .filter_map(|(name, value)| Some((name, value?)))
        .collect()
}

fn all_fields_of(entry: &LoopEntry) -> Vec<(&'static str, Option<FieldValue>)> {
    match entry {
        LoopEntry::Stage(stage) => fields_of_a_stage(stage),
        LoopEntry::PlanGate => vec![("gate", Some(line("plan"))), ("text", None)],
        LoopEntry::CheckGate { text } => vec![
            ("gate", Some(line("check"))),
            ("text", text.as_deref().map(line)),
        ],
    }
}

fn fields_of_a_stage(stage: &LoopStage) -> Vec<(&'static str, Option<FieldValue>)> {
    let arms = (!stage.arms.is_empty()).then(|| FieldValue::Names(stage.arms.clone()));
    let per = match stage.runs {
        StageRuns::Once => None,
        StageRuns::PerRepo => Some(line("repo")),
        StageRuns::PerStep => Some(line("step")),
    };
    vec![
        ("stage", Some(line(&stage.name))),
        ("question", stage.question.as_deref().map(line)),
        ("arms", arms),
        ("per", per),
        ("model", stage.model.as_ref().map(model_block)),
        ("prompt", stage.prompt.clone().map(FieldValue::Text)),
        ("on_fail", stage.on_fail.as_ref().map(on_fail_block)),
    ]
}

fn model_block(model: &ModelSetting) -> FieldValue {
    FieldValue::Block(vec![
        ("agent", model.agent.as_deref().map(line)),
        ("name", model.name.as_deref().map(line)),
        ("effort", model.effort.as_deref().map(line)),
    ])
}

fn on_fail_block(back: &BackTo) -> FieldValue {
    FieldValue::Block(vec![
        ("back_to", Some(line(&back.stage))),
        ("max", Some(FieldValue::Number(back.most_times))),
    ])
}

fn line(text: &str) -> FieldValue {
    FieldValue::Line(text.to_string())
}

#[cfg(test)]
mod tests;
