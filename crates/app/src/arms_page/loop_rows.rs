use std::path::Path;

use tako_protocol::definition::DefinitionPlace;
use tako_protocol::loop_file::{LoopEntry, LoopFields, LoopFile, LoopFileContent};
use tako_protocol::model::ModelSetting;
use tako_protocol::storage::FileError;
use tako_protocol::task::Intent;

use super::nearest::nearest;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoopRow {
    pub name: String,
    pub shown_name: String,
    pub place: DefinitionPlace,
    pub read: Result<ReadLoop, FileError>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadLoop {
    pub stops: Vec<Stop>,
    pub intent: Option<Intent>,
    pub model: Option<ModelSetting>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stop {
    You,
    Stage(String),
}

pub fn loop_rows(loops: &[LoopFile], folder: Option<&Path>) -> Vec<LoopRow> {
    nearest(loops, folder).into_iter().map(row).collect()
}

fn row(file: &LoopFile) -> LoopRow {
    let (shown_name, read) = match &file.content {
        LoopFileContent::Error(error) => (None, Err(error.clone())),
        LoopFileContent::Loop(fields) => (fields.shown_name.clone(), Ok(read(fields))),
    };
    LoopRow {
        name: file.name.clone(),
        shown_name: shown_name.unwrap_or_else(|| file.name.clone()),
        place: file.place.clone(),
        read,
    }
}

fn read(fields: &LoopFields) -> ReadLoop {
    let stops = fields.entries.iter().filter_map(|entry| match entry {
        LoopEntry::Stage(stage) if stage.arms.is_empty() => None,
        LoopEntry::Stage(stage) => Some(Stop::Stage(stage.name.clone())),
        LoopEntry::PlanGate | LoopEntry::CheckGate { .. } => Some(Stop::You),
    });
    ReadLoop {
        stops: stops.collect(),
        intent: fields.intent,
        model: fields.model.clone(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_loop_shows_its_gates_and_the_stages_with_arms() {
        let stage = |name: &str, arms: &[&str]| {
            json!({
                "kind": "stage", "name": name, "arms": arms, "runs": "once",
                "model": null, "on_fail": null,
            })
        };
        let content = json!({"loop": {
            "shown_name": "Debug", "intent": "debug", "learning": "auto", "model": null,
            "entries": [
                stage("predict", &[]),
                stage("plan", &["splitter"]),
                {"kind": "check_gate", "text": null},
                stage("write", &["writer"]),
            ],
        }});
        let file = LoopFile {
            name: "debug".to_string(),
            place: DefinitionPlace::Shipped,
            content: serde_json::from_value(content).unwrap(),
        };
        let rows = loop_rows(&[file], None);
        let read = rows[0].read.as_ref().unwrap();
        assert_eq!(rows[0].shown_name, "Debug");
        assert_eq!(
            read.stops,
            [
                Stop::Stage("plan".to_string()),
                Stop::You,
                Stop::Stage("write".to_string()),
            ]
        );
    }
}
