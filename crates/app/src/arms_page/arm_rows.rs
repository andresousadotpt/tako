use std::path::Path;

use tako_protocol::arm_file::{ArmFields, ArmFile, ArmFileContent, ArmFileList, ArmOffPlace};
use tako_protocol::definition::DefinitionPlace;
use tako_protocol::loop_file::{LoopFile, LoopFileContent};
use tako_protocol::storage::FileError;

use super::nearest::{Definition, nearest};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArmRow {
    pub name: String,
    pub shown_name: String,
    pub place: DefinitionPlace,
    pub read: Result<ReadArm, FileError>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadArm {
    pub fields: ArmFields,
    pub stages: Vec<String>,
    pub off: Vec<ArmOffPlace>,
    pub replaces: Option<Replaces>,
    pub replaced_by: Option<String>,
}

impl ReadArm {
    pub fn is_on(&self) -> bool {
        self.off.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Replaces {
    pub arm: String,
    pub does: bool,
    pub others: Vec<String>,
}

struct Here<'a> {
    files: Vec<&'a ArmFile>,
    loops: Vec<&'a LoopFile>,
    list: &'a ArmFileList,
    folder: Option<&'a Path>,
}

pub fn arm_rows(list: &ArmFileList, loops: &[LoopFile], folder: Option<&Path>) -> Vec<ArmRow> {
    let here = Here {
        files: nearest(&list.files, folder),
        loops: nearest(loops, folder),
        list,
        folder,
    };
    here.files.iter().map(|file| here.row(file)).collect()
}

impl Here<'_> {
    fn row(&self, file: &ArmFile) -> ArmRow {
        let read = match &file.content {
            ArmFileContent::Error(error) => Err(error.clone()),
            ArmFileContent::Arm(fields) => Ok(ReadArm {
                fields: fields.clone(),
                stages: self.stages_of(&file.name, fields),
                off: self.off_places(&file.name),
                replaces: self.replaces(file, fields),
                replaced_by: self.replaced_by(&file.name),
            }),
        };
        ArmRow {
            name: file.name.clone(),
            shown_name: shown_name(file),
            place: file.place.clone(),
            read,
        }
    }

    fn off_places(&self, name: &str) -> Vec<ArmOffPlace> {
        let is_here = |place: &ArmOffPlace| match place {
            ArmOffPlace::Repo { folder } => Some(folder.as_path()) == self.folder,
            ArmOffPlace::Session { .. } | ArmOffPlace::You => true,
        };
        self.list
            .off
            .iter()
            .filter(|off| off.name == name && is_here(&off.place))
            .map(|off| off.place.clone())
            .collect()
    }

    fn stages_of(&self, name: &str, fields: &ArmFields) -> Vec<String> {
        if let Some(stage) = &fields.stage {
            return vec![stage.clone()];
        }
        let names_it = |arm: &String| arm == name || Some(arm) == fields.replaces.as_ref();
        let mut stages: Vec<String> = Vec::new();
        for file in &self.loops {
            let LoopFileContent::Loop(fields) = &file.content else {
                continue;
            };
            for stage in fields.stages() {
                if stage.arms.iter().any(names_it) && !stages.contains(&stage.name) {
                    stages.push(stage.name.clone());
                }
            }
        }
        stages
    }

    fn that_replace(&self, name: &str) -> Vec<&ArmFile> {
        let replacing: Vec<&ArmFile> = self
            .files
            .iter()
            .copied()
            .filter(|file| match &file.content {
                ArmFileContent::Arm(fields) => fields.replaces.as_deref() == Some(name),
                ArmFileContent::Error(_) => false,
            })
            .filter(|file| self.off_places(&file.name).is_empty())
            .collect();
        let nearest_rank = replacing.iter().map(|file| file.rank()).min();
        replacing
            .into_iter()
            .filter(|file| Some(file.rank()) == nearest_rank)
            .collect()
    }

    fn replaced_by(&self, name: &str) -> Option<String> {
        match self.that_replace(name).as_slice() {
            [only] => Some(shown_name(only)),
            _ => None,
        }
    }

    fn replaces(&self, file: &ArmFile, fields: &ArmFields) -> Option<Replaces> {
        let arm = fields.replaces.as_deref()?;
        let nearest = self.that_replace(arm);
        let is_one = nearest.iter().any(|other| other.name == file.name);
        let others: Vec<String> = nearest
            .iter()
            .filter(|other| is_one && other.name != file.name)
            .map(|other| shown_name(other))
            .collect();
        Some(Replaces {
            arm: self.shown_name_of(arm),
            does: is_one && others.is_empty(),
            others,
        })
    }

    fn shown_name_of(&self, name: &str) -> String {
        self.files
            .iter()
            .find(|file| file.name == name)
            .map_or_else(|| name.to_string(), |file| shown_name(file))
    }
}

fn shown_name(file: &ArmFile) -> String {
    match &file.content {
        ArmFileContent::Arm(fields) => fields.shown_name.clone(),
        ArmFileContent::Error(_) => None,
    }
    .unwrap_or_else(|| file.name.clone())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use serde_json::json;
    use tako_protocol::arm_file::ArmIsOff;
    use tako_protocol::types::SessionId;

    use super::*;

    const API: &str = "/Users/example/repos/api";

    fn arm(name: &str, place: DefinitionPlace, replaces: Option<&str>) -> ArmFile {
        let fields = json!({
            "shown_name": null, "tools": ["read"], "model": null, "replaces": replaces,
            "stage": null, "changes": [], "writes_plan": false,
        });
        ArmFile {
            name: name.to_string(),
            place,
            content: ArmFileContent::Arm(serde_json::from_value(fields).unwrap()),
        }
    }

    fn yours() -> DefinitionPlace {
        DefinitionPlace::Yours {
            path: PathBuf::from("/Users/example/.tako/arms/mine.yaml"),
        }
    }

    fn api() -> DefinitionPlace {
        DefinitionPlace::Repo {
            folder: PathBuf::from(API),
            path: PathBuf::from("/Users/example/repos/api/.tako/arms/own.yaml"),
        }
    }

    fn rows_in(folder: Option<&str>, files: Vec<ArmFile>, off: Vec<ArmIsOff>) -> Vec<ArmRow> {
        arm_rows(
            &ArmFileList {
                files,
                off,
                not_trusted: Vec::new(),
            },
            &[],
            folder.map(Path::new),
        )
    }

    fn read(rows: &[ArmRow], name: &str) -> ReadArm {
        let row = rows.iter().find(|row| row.name == name).unwrap();
        row.read.clone().unwrap()
    }

    fn off(name: &str, place: ArmOffPlace) -> ArmIsOff {
        ArmIsOff {
            name: name.to_string(),
            place,
        }
    }

    #[test]
    fn a_repo_s_arm_shows_only_in_that_repo_and_replaces_there() {
        let files = vec![
            arm("reviewer", DefinitionPlace::Shipped, None),
            arm("rust-reviewer", api(), Some("reviewer")),
        ];
        let global = rows_in(None, files.clone(), Vec::new());
        assert_eq!(global.len(), 1);
        assert_eq!(read(&global, "reviewer").replaced_by, None);
        let here = rows_in(Some(API), files, Vec::new());
        assert_eq!(
            read(&here, "reviewer").replaced_by.as_deref(),
            Some("rust-reviewer")
        );
        assert!(read(&here, "rust-reviewer").replaces.unwrap().does);
    }

    #[test]
    fn your_copy_of_a_default_arm_hides_the_default() {
        let files = vec![
            arm("writer", DefinitionPlace::Shipped, None),
            arm("writer", yours(), None),
        ];
        let rows = rows_in(None, files, Vec::new());
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].place, yours());
    }

    #[test]
    fn two_arms_that_replace_the_same_one_name_each_other_until_one_is_off() {
        let files = vec![
            arm("reviewer", DefinitionPlace::Shipped, None),
            arm("rust-reviewer", api(), Some("reviewer")),
            arm("ui-reviewer", api(), Some("reviewer")),
        ];
        let both = rows_in(Some(API), files.clone(), Vec::new());
        let rust = read(&both, "rust-reviewer").replaces.unwrap();
        assert_eq!(
            (rust.does, rust.others),
            (false, vec!["ui-reviewer".to_string()])
        );
        assert_eq!(read(&both, "reviewer").replaced_by, None);
        let one = rows_in(Some(API), files, vec![off("ui-reviewer", ArmOffPlace::You)]);
        assert!(read(&one, "rust-reviewer").replaces.unwrap().does);
        assert!(!read(&one, "ui-reviewer").replaces.unwrap().does);
    }

    #[test]
    fn a_repo_s_replacement_comes_before_yours() {
        let files = vec![
            arm("reviewer", DefinitionPlace::Shipped, None),
            arm("my-reviewer", yours(), Some("reviewer")),
            arm("rust-reviewer", api(), Some("reviewer")),
        ];
        let rows = rows_in(Some(API), files, Vec::new());
        let mine = read(&rows, "my-reviewer").replaces.unwrap();
        assert_eq!((mine.does, mine.others), (false, Vec::new()));
        assert!(read(&rows, "rust-reviewer").replaces.unwrap().does);
    }

    #[test]
    fn an_arm_that_another_repo_turned_off_is_on_here() {
        let files = vec![arm("tester", DefinitionPlace::Shipped, None)];
        let places = vec![
            off(
                "tester",
                ArmOffPlace::Repo {
                    folder: PathBuf::from("/Users/example/repos/web"),
                },
            ),
            off(
                "skeptic",
                ArmOffPlace::Session {
                    session: SessionId("s1".to_string()),
                },
            ),
        ];
        assert!(read(&rows_in(Some(API), files, places), "tester").is_on());
    }

    #[test]
    fn the_stages_come_from_the_loops_that_name_the_arm_or_the_one_it_replaces() {
        let entry = |stage: &str, arm: &str| {
            json!({
                "kind": "stage", "name": stage, "arms": [arm], "runs": "once",
                "model": null, "on_fail": null,
            })
        };
        let content = json!({"loop": {
            "shown_name": null, "intent": null, "learning": "auto", "model": null,
            "entries": [entry("try", "tester"), {"kind": "plan_gate"}, entry("review", "reviewer")],
        }});
        let loops = [LoopFile {
            name: "debug".to_string(),
            place: DefinitionPlace::Shipped,
            content: serde_json::from_value(content).unwrap(),
        }];
        let files = vec![
            arm("tester", DefinitionPlace::Shipped, None),
            arm("rust-reviewer", yours(), Some("reviewer")),
        ];
        let list = ArmFileList {
            files,
            off: Vec::new(),
            not_trusted: Vec::new(),
        };
        let rows = arm_rows(&list, &loops, None);
        assert_eq!(read(&rows, "tester").stages, ["try"]);
        assert_eq!(read(&rows, "rust-reviewer").stages, ["review"]);
    }
}
