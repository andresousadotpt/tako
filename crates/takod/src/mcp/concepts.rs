use std::sync::Arc;

use rmcp::model::Tool;
use serde::Deserialize;
use serde_json::{Value, json};
use tako_protocol::arm::ArmId;
use tako_protocol::storage::RepoId;
use tako_redact::redact;

use super::loop_tools::{CONCEPT_TAG, NOT_YOURS, part_of, read, tool as new_tool};
use crate::daemon::Daemon;
use crate::files::FolderFiles;
use crate::learner;
use crate::learner::tags::NewTag;
use crate::loops::record::{RunArm, TaskRun};

const SCRIBE: &str = "scribe";
const MOST_FILES: usize = 5;
const LONGEST_NAME: usize = 60;
const LONGEST_ABOUT: usize = 200;
const MOST_NAMES: usize = 30;
const ABOUT: &str = "Say which concept the files of this task are about, like OAuth or retries. Call it once for each concept. Use a name from the list below when one fits.";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TagArgs {
    name: String,
    about: String,
    #[serde(default)]
    files: Vec<String>,
}

struct Sorted {
    found: Vec<(RepoId, String)>,
    not_in_the_repo: Vec<String>,
}

pub fn is_the_scribe(own: &RunArm) -> bool {
    own.name == SCRIBE
}

pub fn tool(daemon: &Daemon, run: &TaskRun) -> Tool {
    let repos: Vec<RepoId> = run.places.iter().map(|(repo, _)| repo.clone()).collect();
    let handoffs = run.arms.iter().filter_map(|arm| arm.handoff.as_ref());
    let files: Vec<String> = handoffs.flat_map(|own| own.files.clone()).collect();
    let names = daemon
        .learner()
        .nearest_concepts(&repos, &files, MOST_NAMES);
    let schema = json!({
        "type": "object",
        "properties": {
            "name": { "type": "string", "maxLength": LONGEST_NAME, "description": "The concept, in the words a developer would search for" },
            "about": { "type": "string", "maxLength": LONGEST_ABOUT, "description": "What it is, in one line" },
            "files": { "type": "array", "items": { "type": "string" }, "maxItems": MOST_FILES, "description": "The files that show it best, as paths from the root of the repo" }
        },
        "required": ["name", "about"]
    });
    let about = if names.is_empty() {
        ABOUT.to_string()
    } else {
        format!("{ABOUT}\n\nNames so far: {}.", names.join(", "))
    };
    new_tool(CONCEPT_TAG, about, schema)
}

pub async fn tag(daemon: Arc<Daemon>, arm: &ArmId, arguments: Value) -> Result<String, String> {
    let args: TagArgs = read(arguments, CONCEPT_TAG)?;
    let (run, own) = part_of(&daemon, arm)
        .filter(|(_, own)| is_the_scribe(own))
        .ok_or(NOT_YOURS)?;
    let name = one_line("name", &args.name, LONGEST_NAME)?;
    let about = one_line("about", &args.about, LONGEST_ABOUT)?;
    if args.files.len() > MOST_FILES {
        return Err(format!("Name at most {MOST_FILES} files."));
    }
    let sorted = sort(&daemon, &run, &own, args.files).await;
    let left_out = sorted.not_in_the_repo.join(", ");
    if sorted.found.is_empty() && !left_out.is_empty() {
        return Err(format!("Not in the repo: {left_out}."));
    }
    let known_values = daemon.secret_values();
    let count = sorted.found.len();
    let files = sorted.found.into_iter();
    let files = files.map(|(repo, file)| (repo, redact(&file, &known_values)));
    let new = NewTag {
        name: redact(&name, &known_values),
        about: redact(&about, &known_values),
        files: files.collect(),
    };
    let saved = learner::tag(&daemon, new)
        .map_err(|error| format!("tako can't save the concept: {error}."))?;
    let mut said = format!("Tagged {count} of your files with {saved}.");
    if !left_out.is_empty() {
        said.push_str(&format!(" Not in the repo: {left_out}."));
    }
    Ok(said)
}

fn one_line(field: &str, text: &str, longest: usize) -> Result<String, String> {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.is_empty() {
        return Err(format!("A concept needs a {field}."));
    }
    if text.chars().count() > longest {
        return Err(format!("Keep {field} under {longest} characters."));
    }
    Ok(text)
}

async fn sort(daemon: &Daemon, run: &TaskRun, own: &RunArm, files: Vec<String>) -> Sorted {
    let (mine, others): (Vec<_>, Vec<_>) =
        run.places.iter().partition(|(repo, _)| *repo == own.repo);
    let mut listed = Vec::new();
    for (repo, place) in mine.into_iter().chain(others) {
        if let Ok(files) = daemon.file_lists().files(place.folder()).await {
            listed.push((repo, files));
        }
    }
    let mut sorted = Sorted {
        found: Vec::new(),
        not_in_the_repo: Vec::new(),
    };
    for file in files {
        let holds_it = |(_, files): &&(&RepoId, FolderFiles)| {
            let mut paths = files.paths.iter();
            paths.any(|path| AsRef::<str>::as_ref(path) == file)
        };
        match listed.iter().find(holds_it) {
            Some((repo, _)) => sorted.found.push(((*repo).clone(), file)),
            None => sorted.not_in_the_repo.push(file),
        }
    }
    sorted
}
