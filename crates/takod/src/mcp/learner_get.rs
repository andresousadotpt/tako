use std::path::{Path, PathBuf};
use std::sync::Arc;

use rmcp::model::Tool;
use serde::Deserialize;
use serde_json::{Value, json};
use tako_protocol::arm::ArmId;
use tako_protocol::learner::{Ability, Area, LearnerAreaResult};
use tako_protocol::storage::RepoId;
use time::OffsetDateTime;

use super::history::place_of;
use super::tools::schema_object;
use crate::attach_methods::arm_record;
use crate::daemon::Daemon;

pub const LEARNER_GET: &str = "learner_get";

const ABOUT: &str =
    "What the user knows about a file, a folder, or a concept. Use it to explain at their level.";
const ONE_OF_THEM: &str = "Give a path or a concept, not both.";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct GetArgs {
    path: Option<PathBuf>,
    concept: Option<String>,
}

pub fn tool() -> Tool {
    let schema = json!({
        "type": "object",
        "properties": {
            "path": { "type": "string", "description": "A file or a folder in your repo" },
            "concept": { "type": "string", "description": "A concept, like OAuth" }
        }
    });
    Tool::new(LEARNER_GET, ABOUT, schema_object(schema))
}

pub async fn read(daemon: Arc<Daemon>, arm: &ArmId, arguments: Value) -> Result<String, String> {
    let args: GetArgs = serde_json::from_value(arguments)
        .map_err(|error| format!("The learner_get arguments are wrong: {error}."))?;
    let arm = arm.clone();
    let reading = tokio::task::spawn_blocking(move || {
        let (area, concepts) = match (args.path, args.concept) {
            (Some(path), None) => {
                let (repo, path) = in_a_repo(&daemon, &arm, &path)?;
                let concepts = daemon.learner().concepts_of(&repo, &path);
                (Area::Code { repo, path }, concepts)
            }
            (None, Some(name)) => (Area::Concept { name }, Vec::new()),
            _ => return Err(ONE_OF_THEM.to_string()),
        };
        let known = daemon.learner().area(&area, OffsetDateTime::now_utc());
        Ok(said(&known, &concepts))
    });
    reading.await.map_err(|error| error.to_string())?
}

fn in_a_repo(daemon: &Daemon, arm: &ArmId, path: &Path) -> Result<(RepoId, String), String> {
    let (file, record) = arm_record(daemon, arm).map_err(|error| error.message)?;
    let own = record.place.map(|place| place.folder().to_path_buf());
    let own = own.map(|folder| (record.repo, folder));
    let yours = file
        .repos
        .into_iter()
        .map(|entry| (entry.repo, entry.folder));
    let repos: Vec<(RepoId, PathBuf)> = own
        .into_iter()
        .chain(yours)
        .filter_map(|(repo, folder)| Some((repo, folder.canonicalize().ok()?)))
        .collect();
    let folders: Vec<PathBuf> = repos.iter().map(|(_, folder)| folder.clone()).collect();
    let place = place_of(&folders, path)?;
    let found = repos
        .into_iter()
        .find(|(_, folder)| *folder == place.folder);
    let (repo, _) = found.ok_or_else(|| format!("{} isn't in your repo.", path.display()))?;
    let path = if place.path == "." {
        String::new()
    } else {
        place.path
    };
    Ok((repo, path))
}

fn said(known: &LearnerAreaResult, concepts: &[String]) -> String {
    let mut lines = vec![format!(
        "Level {} of 5: {}.",
        known.level,
        in_words(known.level)
    )];
    let has_answers = known.abilities.iter().any(|own| own.right.answers > 0);
    if has_answers {
        lines.push(format!("Weakest ability: {}.", name_of(known.weakest)));
    }
    if let Some(day) = known.last_proven.as_deref().and_then(|at| at.get(..10)) {
        lines.push(format!("Last proven: {day}."));
    }
    if known.check_is_due {
        lines.push("That's long ago, so they may have forgotten some of it.".to_string());
    }
    if !concepts.is_empty() {
        lines.push(format!("Concepts: {}.", concepts.join(", ")));
    }
    lines.join("\n")
}

fn in_words(level: u8) -> &'static str {
    match level {
        0 => "it's new to the user",
        1 => "the user has started on it",
        2 => "the user can do a part of it, with hints",
        3 => "the user can fill in the parts you leave out",
        4 => "the user knows it, and can explain it",
        _ => "the user knows it, and can do it alone",
    }
}

fn name_of(ability: Ability) -> &'static str {
    match ability {
        Ability::Understanding => "understanding the ideas",
        Ability::Reading => "reading the code",
        Ability::Debugging => "debugging",
    }
}
