use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use gpui::App;
use tako_protocol::definition::DefinitionPlace;
use tako_protocol::loop_file::{LoopEntry, LoopFile, LoopFileContent};
use tako_terminal::visible;

use crate::arms_page::nearest::{Definition, nearest};
use crate::labels;
use crate::parts::repo_badge::name_of_folder;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub name: String,
    pub label: String,
}

pub fn choices(files: &[LoopFile], folders: &[PathBuf], cx: &App) -> Vec<Choice> {
    listed(files, folders, &|folder| name_of_folder(folder, cx))
}

pub fn loops_for_a_bot(files: &[LoopFile], folders: &[PathBuf], cx: &App) -> Vec<Choice> {
    let waits_for_you = |name: &str| {
        let mut named = files.iter().filter(|file| file.name == name);
        named.any(|file| match &file.content {
            LoopFileContent::Loop(fields) => fields
                .entries
                .iter()
                .any(|entry| matches!(entry, LoopEntry::CheckGate { .. })),
            LoopFileContent::Error(_) => false,
        })
    };
    let mut choices = choices(files, folders, cx);
    choices.retain(|choice| !waits_for_you(&choice.name));
    choices
}

fn listed(
    files: &[LoopFile],
    folders: &[PathBuf],
    name_of: &dyn Fn(&Path) -> String,
) -> Vec<Choice> {
    let places: Vec<Option<&Path>> = if folders.is_empty() {
        vec![None]
    } else {
        folders
            .iter()
            .map(|folder| Some(folder.as_path()))
            .collect()
    };
    let mut names = BTreeSet::new();
    let mut found: Vec<&LoopFile> = places
        .into_iter()
        .flat_map(|folder| from_the_repo_first(files, folder))
        .filter(|file| names.insert(file.name.clone()))
        .collect();
    found.sort_by_key(|file| std::cmp::Reverse(file.rank()));
    found
        .into_iter()
        .filter_map(|file| choice(file, name_of))
        .collect()
}

fn from_the_repo_first<'a>(files: &'a [LoopFile], folder: Option<&Path>) -> Vec<&'a LoopFile> {
    let mut usable: Vec<&LoopFile> = nearest(files, folder)
        .into_iter()
        .filter(|file| file.is_usable())
        .collect();
    usable.sort_by_key(|file| file.rank());
    usable
}

fn choice(file: &LoopFile, name_of: &dyn Fn(&Path) -> String) -> Option<Choice> {
    let LoopFileContent::Loop(fields) = &file.content else {
        return None;
    };
    let shown = match &fields.shown_name {
        Some(shown) => visible(shown),
        None => labels::task::capitalized(&visible(&file.name)),
    };
    let label = match &file.place {
        DefinitionPlace::Repo { folder, .. } => format!("{shown}  ·  {}", name_of(folder)),
        DefinitionPlace::Yours { .. } | DefinitionPlace::Shipped => shown,
    };
    Some(Choice {
        name: file.name.clone(),
        label,
    })
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    const API: &str = "/repos/api";
    const WEB: &str = "/repos/web";

    fn file(name: &str, shown: Option<&str>, place: Value) -> LoopFile {
        serde_json::from_value(json!({
            "name": name, "place": place,
            "content": {"loop": {
                "shown_name": shown, "intent": null, "learning": "auto", "model": null,
                "entries": [],
            }},
        }))
        .unwrap()
    }

    fn broken(name: &str, place: Value) -> LoopFile {
        serde_json::from_value(json!({
            "name": name, "place": place,
            "content": {"error": {
                "path": "/x.yaml", "line": 1, "column": 1, "message": "Unknown field: stagse",
            }},
        }))
        .unwrap()
    }

    fn shipped() -> Value {
        json!({"source": "shipped"})
    }

    fn yours() -> Value {
        json!({"source": "yours", "path": "/Users/example/.tako/loops/x.yaml"})
    }

    fn repo(folder: &str) -> Value {
        json!({"source": "repo", "folder": folder, "path": format!("{folder}/.tako/loops/x.yaml")})
    }

    fn labels_of(files: &[LoopFile], folders: &[&str]) -> Vec<String> {
        let folders: Vec<PathBuf> = folders.iter().map(PathBuf::from).collect();
        let name_of = |folder: &Path| folder.file_name().unwrap().display().to_string();
        let listed = listed(files, &folders, &name_of);
        listed.into_iter().map(|choice| choice.label).collect()
    }

    #[test]
    fn loops_of_a_repo_come_last_and_name_it() {
        let files = [
            file("careful", None, repo(API)),
            file("feature", Some("Feature"), shipped()),
            file("mine", None, yours()),
        ];
        assert_eq!(
            labels_of(&files, &[API]),
            ["Feature", "Mine", "Careful  ·  api"]
        );
        assert_eq!(labels_of(&files, &[WEB]), ["Feature", "Mine"]);
        assert_eq!(labels_of(&files, &[]), ["Feature", "Mine"]);
    }

    #[test]
    fn one_name_shows_once_from_the_first_place_that_has_it() {
        let files = [
            file("feature", Some("Feature"), shipped()),
            file("feature", None, repo(WEB)),
            file("feature", None, repo(API)),
        ];
        assert_eq!(labels_of(&files, &[API, WEB]), ["Feature  ·  api"]);
        assert_eq!(labels_of(&files, &[WEB, API]), ["Feature  ·  web"]);
    }

    #[test]
    fn a_loop_that_cant_run_isnt_there() {
        let files = [
            file("feature", Some("Feature"), shipped()),
            broken("feature", repo(API)),
            broken("careful", repo(API)),
        ];
        assert_eq!(labels_of(&files, &[API]), ["Feature"]);
    }
}
