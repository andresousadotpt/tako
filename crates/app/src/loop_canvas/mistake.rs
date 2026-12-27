use tako_protocol::arm_file::ArmFileList;
use tako_protocol::definition::DefinitionPlace;
use tako_protocol::loop_change::{EntryLines, LoopText};
use tako_protocol::loop_file::{LoopEntry, LoopFields, LoopFileContent};
use tako_protocol::storage::FileError;
use tako_terminal::visible;

use super::Picked;

pub fn mistake_in(
    text: &LoopText,
    place: &DefinitionPlace,
    arms: &ArmFileList,
) -> Option<FileError> {
    match &text.content {
        LoopFileContent::Error(error) => Some(error.clone()),
        LoopFileContent::Loop(fields) => arm_with_no_file(text, fields, place, arms),
    }
}

fn arm_with_no_file(
    text: &LoopText,
    fields: &LoopFields,
    place: &DefinitionPlace,
    arms: &ArmFileList,
) -> Option<FileError> {
    let is_hidden = match place {
        DefinitionPlace::Repo { folder, .. } => arms.not_trusted.contains(folder),
        DefinitionPlace::Yours { .. } => false,
        DefinitionPlace::Shipped => true,
    };
    if arms.files.is_empty() || is_hidden {
        return None;
    }
    let has_a_file = |arm: &String| arms.files.iter().any(|file| file.name == *arm);
    let (at, arm) = fields.entries.iter().enumerate().find_map(|(at, entry)| {
        let LoopEntry::Stage(stage) = entry else {
            return None;
        };
        let arm = stage.arms.iter().find(|arm| !has_a_file(arm))?;
        Some((at, arm.clone()))
    })?;
    Some(FileError {
        path: text.path.clone()?,
        line: line_of_an_arm(text, at, &arm).map(|line| line as u64),
        column: None,
        message: format!("No arm is named {}.", visible(&arm)),
    })
}

pub fn line_of(text: &LoopText, picked: &Picked) -> Option<usize> {
    match picked {
        Picked::Arm { at, arm } => line_of_an_arm(text, *at, arm),
        Picked::Entry { at } => Some(text.entry_lines.get(*at)?.first as usize),
    }
}

fn line_of_an_arm(text: &LoopText, at: usize, arm: &str) -> Option<usize> {
    let EntryLines { first, last } = *text.entry_lines.get(at)?;
    let lines = text.text.lines().enumerate();
    let own = lines
        .map(|(before, line)| (before + 1, line))
        .skip_while(|(number, _)| (*number as u64) < first)
        .take_while(|(number, _)| *number as u64 <= last)
        .skip_while(|(_, line)| {
            !line
                .trim_start()
                .trim_start_matches("- ")
                .starts_with("arms:")
        });
    own.into_iter()
        .find(|(_, line)| names_in(line).any(|name| name == arm))
        .map(|(number, _)| number)
}

fn names_in(line: &str) -> impl Iterator<Item = &str> {
    let is_in_a_name = |letter: char| letter.is_alphanumeric() || letter == '-' || letter == '_';
    line.split(move |letter: char| !is_in_a_name(letter))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use serde_json::{Value, json};

    use super::*;

    const TEXT: &str = "name: careful
stages:
    - stage: write
      arms: [writer]
    - stage: review
      arms:
          - reviewer
          - rollback-check
";

    fn stage(name: &str, arms: &[&str]) -> Value {
        json!({
            "kind": "stage", "name": name, "arms": arms, "runs": "once",
            "model": null, "on_fail": null,
        })
    }

    fn text() -> LoopText {
        serde_json::from_value(json!({
            "path": "/Users/example/.tako/loops/careful.yaml",
            "text": TEXT,
            "hash": "h1",
            "content": {"loop": {
                "shown_name": null, "intent": null, "learning": "auto", "model": null,
                "entries": [
                    stage("write", &["writer"]),
                    stage("review", &["reviewer", "rollback-check"]),
                ],
            }},
            "entry_lines": [{"first": 3, "last": 4}, {"first": 5, "last": 8}],
        }))
        .unwrap()
    }

    fn arms(names: &[&str]) -> ArmFileList {
        let files: Vec<Value> = names
            .iter()
            .map(|name| {
                json!({"name": name, "place": {"source": "shipped"}, "content": {"arm": {
                    "shown_name": null, "tools": [], "model": null, "replaces": null,
                    "stage": null, "changes": [], "writes_plan": false,
                }}})
            })
            .collect();
        serde_json::from_value(json!({"files": files, "off": [], "not_trusted": []})).unwrap()
    }

    fn yours() -> DefinitionPlace {
        DefinitionPlace::Yours {
            path: PathBuf::from("/Users/example/.tako/loops/careful.yaml"),
        }
    }

    #[test]
    fn a_picked_part_has_its_own_line() {
        let arm = |at, arm: &str| Picked::Arm {
            at,
            arm: arm.to_string(),
        };
        assert_eq!(line_of(&text(), &arm(0, "writer")), Some(4));
        assert_eq!(line_of(&text(), &arm(1, "rollback-check")), Some(8));
        assert_eq!(line_of(&text(), &arm(1, "rollback")), None);
        assert_eq!(line_of(&text(), &Picked::Entry { at: 1 }), Some(5));
    }

    #[test]
    fn an_arm_with_no_file_is_a_mistake_on_its_line() {
        let all = arms(&["writer", "reviewer", "rollback-check"]);
        assert_eq!(mistake_in(&text(), &yours(), &all), None);
        let mistake = mistake_in(&text(), &yours(), &arms(&["writer", "reviewer"])).unwrap();
        assert_eq!(mistake.line, Some(8));
        assert_eq!(mistake.message, "No arm is named rollback-check.");
        assert_eq!(mistake_in(&text(), &yours(), &arms(&[])), None);
    }
}
