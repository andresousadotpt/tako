use std::path::{Path, PathBuf};

use tako_protocol::CallError;
use tako_protocol::definition::DefinitionPlace;
use tako_protocol::loop_file::{LoopFile, LoopFileContent, LoopList};

use crate::arms_page::labels::{auto_picks_it_for, stages};
use crate::arms_page::nearest::{Definition, nearest};
use crate::sessions;

pub const AUTO: &str = "auto";
pub const URGENT: &str = "urgent";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedLoop {
    pub name: String,
    pub about: String,
    pub repo: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Loops {
    pub listed: Vec<ListedLoop>,
    by_default: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoopOfTask {
    ByDefault(Option<String>),
    Named(String),
}

impl LoopOfTask {
    pub fn name(&self) -> &str {
        match self {
            LoopOfTask::ByDefault(name) => name.as_deref().unwrap_or(AUTO),
            LoopOfTask::Named(name) => name,
        }
    }

    pub fn on_the_chip(&self) -> Option<&str> {
        Some(self.name()).filter(|name| *name != AUTO)
    }
}

impl Loops {
    pub fn of(list: &LoopList, folder: Option<&Path>) -> Loops {
        let usable = nearest(&list.files, folder).into_iter();
        Loops {
            listed: usable.filter_map(listed).collect(),
            by_default: list.runs_by_default.clone(),
        }
    }

    pub fn has(&self, name: &str) -> bool {
        name == AUTO || self.listed.iter().any(|listed| listed.name == name)
    }

    pub fn text_with(&self, name: &str, task: &str) -> String {
        if name == self.by_default.as_deref().unwrap_or(AUTO) {
            task.to_string()
        } else {
            with_the_name(name, task)
        }
    }
}

pub fn with_the_name(name: &str, task: &str) -> String {
    format!("/{name} {task}")
}

fn listed(file: &LoopFile) -> Option<ListedLoop> {
    let LoopFileContent::Loop(fields) = &file.content else {
        return None;
    };
    let its_stages = || {
        let names: Vec<String> = fields.stages().map(|stage| stage.name.clone()).collect();
        stages(&names)
    };
    let (about, repo) = match &file.place {
        DefinitionPlace::Shipped => (auto_picks_it_for(fields.intent).to_string(), None),
        DefinitionPlace::Yours { .. } => (its_stages(), None),
        DefinitionPlace::Repo { folder, .. } => (its_stages(), Some(sessions::folder_name(folder))),
    };
    Some(ListedLoop {
        name: file.name().to_string(),
        about,
        repo,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShownLoops {
    WaitForTakod,
    Reading,
    Failed(String),
    Found(Loops),
}

impl ShownLoops {
    pub fn found(&self) -> Option<&Loops> {
        match self {
            ShownLoops::Found(loops) => Some(loops).filter(|loops| !loops.listed.is_empty()),
            ShownLoops::WaitForTakod | ShownLoops::Reading | ShownLoops::Failed(_) => None,
        }
    }

    pub fn by_default(&self) -> LoopOfTask {
        LoopOfTask::ByDefault(self.found().and_then(|loops| loops.by_default.clone()))
    }
}

pub struct LoopSearch {
    asked: Option<Asked>,
    calls: u64,
    shown: ShownLoops,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    call: u64,
    pub folder: Option<PathBuf>,
}

impl Default for LoopSearch {
    fn default() -> LoopSearch {
        LoopSearch {
            asked: None,
            calls: 0,
            shown: ShownLoops::Reading,
        }
    }
}

impl LoopSearch {
    pub fn shown(&self) -> &ShownLoops {
        &self.shown
    }

    pub fn wait_for_takod(&mut self) {
        self.asked = None;
        self.shown = ShownLoops::WaitForTakod;
    }

    pub fn read_again(&mut self) {
        self.asked = None;
    }

    pub fn next_call(&mut self, folder: Option<PathBuf>) -> Option<Asked> {
        if self
            .asked
            .as_ref()
            .is_some_and(|last| last.folder == folder)
        {
            return None;
        }
        if self.shown == ShownLoops::WaitForTakod {
            self.shown = ShownLoops::Reading;
        }
        self.calls += 1;
        let asked = Asked {
            call: self.calls,
            folder,
        };
        self.asked = Some(asked.clone());
        Some(asked)
    }

    pub fn answer(&mut self, asked: &Asked, answer: Result<LoopList, CallError>) {
        if self.asked.as_ref() != Some(asked) {
            return;
        }
        self.shown = match answer {
            Ok(list) => ShownLoops::Found(Loops::of(&list, asked.folder.as_deref())),
            Err(error) => ShownLoops::Failed(error.to_string()),
        };
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Typed<'a> {
    NoLoop,
    PartOfAName(&'a str),
    WholeName(&'a str),
    NameAndTask { name: &'a str, task: &'a str },
}

impl Typed<'_> {
    pub fn read(text: &str) -> Typed<'_> {
        let Some(after_slash) = text.trim_start().strip_prefix('/') else {
            return Typed::NoLoop;
        };
        let Some((name, rest)) = after_slash.split_once(char::is_whitespace) else {
            return Typed::PartOfAName(after_slash);
        };
        match (name, rest.trim()) {
            ("", _) => Typed::NoLoop,
            (name, "") => Typed::WholeName(name),
            (name, task) => Typed::NameAndTask { name, task },
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    const API: &str = "/repos/api";

    fn file(name: &str, intent: Option<&str>, place: Value) -> Value {
        let stage = |name: &str| {
            json!({
                "kind": "stage", "name": name, "arms": [], "runs": "once", "model": null,
                "on_fail": null,
            })
        };
        json!({
            "name": name, "place": place,
            "content": {"loop": {
                "shown_name": null, "intent": intent, "learning": "auto", "model": null,
                "entries": [stage("read"), {"kind": "plan_gate"}, stage("write")],
            }},
        })
    }

    fn list() -> LoopList {
        let repo = |path: &str| json!({"source": "repo", "folder": path, "path": "/x.yaml"});
        serde_json::from_value(json!({
            "files": [
                file("feature", Some("feature"), json!({"source": "shipped"})),
                file("debug", Some("debug"), json!({"source": "shipped"})),
                file("mine", Some("debug"), json!({"source": "yours", "path": "/x.yaml"})),
                file("careful", None, repo(API)),
                file("other", None, repo("/repos/web")),
            ],
            "runs_by_default": "feature",
        }))
        .unwrap()
    }

    #[test]
    fn a_shipped_loop_says_when_to_use_it_and_others_name_their_stages() {
        let loops = Loops::of(&list(), Some(Path::new(API)));
        let shown: Vec<_> = loops
            .listed
            .iter()
            .map(|listed| {
                let repo = listed.repo.as_deref();
                (listed.name.as_str(), listed.about.as_str(), repo)
            })
            .collect();
        assert_eq!(
            shown,
            [
                ("feature", "Building something new", None),
                ("debug", "An error or a bug", None),
                ("mine", "Read, Write", None),
                ("careful", "Read, Write", Some("api")),
            ]
        );
    }

    #[test]
    fn only_a_loop_that_isnt_your_default_goes_in_the_text() {
        let loops = Loops::of(&list(), None);
        assert_eq!(loops.text_with("feature", "Add retry"), "Add retry");
        assert_eq!(loops.text_with("debug", "Add retry"), "/debug Add retry");
        assert_eq!(loops.text_with("auto", "Add retry"), "/auto Add retry");
        let on_auto = Loops::default();
        assert_eq!(on_auto.text_with("auto", "Add retry"), "Add retry");
    }

    #[test]
    fn a_slash_at_the_start_names_a_loop() {
        let task = "it fails twice";
        for (text, typed) in [
            ("login fails", Typed::NoLoop),
            ("src/login fails", Typed::NoLoop),
            ("/ login", Typed::NoLoop),
            ("/", Typed::PartOfAName("")),
            (" /de", Typed::PartOfAName("de")),
            ("/debug ", Typed::WholeName("debug")),
            (
                "/debug  it fails twice ",
                Typed::NameAndTask {
                    name: "debug",
                    task,
                },
            ),
        ] {
            assert_eq!(Typed::read(text), typed, "{text}");
        }
    }

    #[test]
    fn an_answer_for_another_folder_doesnt_count() {
        let mut search = LoopSearch::default();
        let old = search.next_call(None).unwrap();
        assert_eq!(search.next_call(None), None);
        let new = search.next_call(Some(PathBuf::from(API))).unwrap();
        search.answer(&old, Ok(list()));
        assert_eq!(search.shown(), &ShownLoops::Reading);
        search.answer(&new, Ok(list()));
        assert_eq!(search.shown().found().unwrap().listed.len(), 4);
    }
}
