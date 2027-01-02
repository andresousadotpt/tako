pub mod change;
mod trigger;

use std::collections::BTreeMap;
use std::path::{Component, Path};

use serde::Deserialize;
use serde_json::{Map, Value};
use tako_protocol::agent::PermissionMode;
use tako_protocol::bot::setup::ReadsOthers;
use tako_protocol::bot::{Face, Reports};
use tako_protocol::loop_file::{LoopEntry, LoopFields};
use tako_protocol::repo_or_folder::RepoOrFolder;
use tako_protocol::rule::RuleScope;
use tako_protocol::storage::FileError;

use super::fields::{Fields, one_of};
use super::folder::{DefinitionFile, Kind};
use super::loop_file::{LOOPS, Loop};
use super::shipped::shipped_loops;
use super::{arm, name, permissions};
use crate::file_methods::error_at;
use crate::yaml::{self, file_error};

pub use trigger::{Heartbeat, Trigger, Watches};

pub const BOTS: Kind<Bot> = Kind {
    folder: "bots",
    extensions: &[arm::MARKDOWN],
    parse,
};

const A_BOT_FILE: &str = "a bot file";
const FIELDS: [&str; 10] = [
    "name",
    "face",
    "trigger",
    "repos",
    "loop",
    "knowledge",
    "mcp",
    "mode",
    "permissions",
    "reports",
];
const LISTS: [(&str, &str); 3] = [
    ("repos", "[~/repos/api]"),
    ("knowledge", "[library, notes]"),
    ("mcp", "[sentry]"),
];
const MODES: [&str; 5] = [
    "read-only",
    "ask",
    "accept-edits",
    "auto-review",
    "full-access",
];
const MODEL: &str = "model";
const LIBRARY: &str = "library";
const NOTES: &str = "notes";
const IMAGE: &str = "png";

#[derive(Debug, Clone, PartialEq)]
pub struct Bot {
    pub name: String,
    pub face: Face,
    pub trigger: Trigger,
    pub repos: Vec<String>,
    pub loop_name: Option<String>,
    pub knowledge: Knowledge,
    pub mcp: Vec<String>,
    pub mode: PermissionMode,
    pub permissions: Value,
    pub reports: Option<Reports>,
    pub goal: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Knowledge {
    pub library: bool,
    pub notes: bool,
    pub paths: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct BotYaml {
    name: String,
    face: Option<String>,
    #[serde(default)]
    repos: Vec<String>,
    #[serde(rename = "loop")]
    loop_name: Option<String>,
    knowledge: Option<Vec<String>>,
    #[serde(default)]
    mcp: Vec<String>,
    mode: Option<String>,
    #[serde(default)]
    permissions: Value,
    reports: Option<Reports>,
    #[serde(default, rename = "trigger")]
    _trigger: Value,
}

impl Bot {
    pub fn reads_text_from_others(&self) -> Option<ReadsOthers> {
        let starts_from_outside = matches!(
            self.trigger,
            Trigger::Heartbeat(_) | Trigger::Webhook { .. }
        );
        if starts_from_outside {
            return Some(ReadsOthers::ItsTrigger);
        }
        (!self.mcp.is_empty()).then_some(ReadsOthers::ItsMcpServers)
    }
}

fn parse(path: &Path, text: &str) -> Result<Bot, FileError> {
    let split =
        yaml::split_frontmatter(text).map_err(|error| file_error(path, error.to_string()))?;
    let Some(frontmatter) = split.yaml else {
        return Err(file_error(path, arm::NO_FRONTMATTER));
    };
    let fields = Fields::of_frontmatter(path, frontmatter);
    refuse_a_model(&fields)?;
    let values = fields.check_names(&FIELDS, A_BOT_FILE)?;
    fields.check_has_name(&values, "bot")?;
    let trigger = trigger::read(&fields, &values)?;
    check_shapes(&fields, &values)?;
    let yaml: BotYaml = fields.parse()?;
    let goal = split.body.trim().to_string();
    let bot = bot_of(path, yaml, trigger, goal)
        .map_err(|(field, message)| fields.error_at(None, field, message))?;
    permissions::check(&fields, path, RuleScope::Bot, &bot.permissions)?;
    if bot.goal.is_empty() {
        let message = "The bot needs a goal. Write it under the frontmatter.";
        return Err(file_error(path, message));
    }
    Ok(bot)
}

fn refuse_a_model(fields: &Fields) -> Result<(), FileError> {
    let values: Value = fields.parse()?;
    if values.get(MODEL).is_none() {
        return Ok(());
    }
    let message = "A bot sets no model. It uses your default. Remove this field.".to_string();
    Err(fields.error_at(None, MODEL, message))
}

fn check_shapes(fields: &Fields, values: &Map<String, Value>) -> Result<(), FileError> {
    for (field, example) in LISTS {
        let is_a_list = values.get(field).is_none_or(|value| {
            value
                .as_array()
                .is_some_and(|items| items.iter().all(Value::is_string))
        });
        if !is_a_list {
            let message = format!("{field} must be a list, like {example}.");
            return Err(fields.error_at(None, field, message));
        }
    }
    match values.get("reports") {
        Some(reports) if serde_json::from_value::<Reports>(reports.clone()).is_err() => {
            let message = "reports must be notification or tako.".to_string();
            Err(fields.error_at(None, "reports", message))
        }
        _ => Ok(()),
    }
}

fn bot_of(
    path: &Path,
    yaml: BotYaml,
    trigger: Trigger,
    goal: String,
) -> Result<Bot, (&'static str, String)> {
    let at = |field: &'static str| move |message: String| (field, message);
    name::check_matches_file(&yaml.name, path).map_err(at("name"))?;
    name::check_is_free(&yaml.name, "bot").map_err(at("name"))?;
    if let Some(loop_name) = &yaml.loop_name {
        name::check(loop_name).map_err(at("loop"))?;
    }
    for server in &yaml.mcp {
        crate::mcp::list::check_name(server).map_err(at("mcp"))?;
    }
    for repo in &yaml.repos {
        check_full_path(repo).map_err(at("repos"))?;
    }
    let bot = Bot {
        name: yaml.name,
        face: face_of(yaml.face.as_deref()).map_err(at("face"))?,
        trigger,
        repos: yaml.repos,
        loop_name: yaml.loop_name,
        knowledge: knowledge_of(yaml.knowledge),
        mcp: yaml.mcp,
        mode: mode_of(yaml.mode.as_deref()).map_err(at("mode"))?,
        permissions: yaml.permissions,
        reports: yaml.reports,
        goal,
    };
    check_mode(&bot).map_err(at("mode"))?;
    Ok(bot)
}

fn face_of(face: Option<&str>) -> Result<Face, String> {
    let drawn = match face {
        None | Some("initials") => Face::Initials,
        Some("robot") => Face::Robot,
        Some("cat") => Face::Cat,
        Some("ghost") => Face::Ghost,
        Some("frog") => Face::Frog,
        Some(image) => {
            let path = Path::new(image);
            let is_png = path.extension().is_some_and(|extension| extension == IMAGE);
            if !is_png || !stays_inside(path) {
                return Err(format!(
                    "{image:?} isn't a face. Use robot, cat, ghost, frog, initials, or an image next to the bot's file, like faces/me.png."
                ));
            }
            Face::Image(image.into())
        }
    };
    Ok(drawn)
}

fn stays_inside(path: &Path) -> bool {
    path.components()
        .all(|part| matches!(part, Component::Normal(_)))
}

fn mode_of(mode: Option<&str>) -> Result<PermissionMode, String> {
    let Some(mode) = mode else {
        return Ok(PermissionMode::Ask);
    };
    let known = MODES.iter().position(|known| *known == mode);
    known
        .map(|place| PermissionMode::ALL[place])
        .ok_or_else(|| format!("{mode:?} isn't a mode. Use {}.", one_of(&MODES)))
}

fn check_mode(bot: &Bot) -> Result<(), String> {
    let acts_without_you = matches!(
        bot.mode,
        PermissionMode::AutoReview | PermissionMode::FullAccess
    );
    if acts_without_you && bot.reads_text_from_others().is_some() {
        return Err(format!(
            "This bot reads text from other people, so it can't use {}. Use ask or accept-edits, and allow what it needs under permissions.",
            bot.mode.name()
        ));
    }
    Ok(())
}

fn knowledge_of(named: Option<Vec<String>>) -> Knowledge {
    let Some(named) = named else {
        return Knowledge {
            library: true,
            notes: false,
            paths: Vec::new(),
        };
    };
    let (words, paths): (Vec<String>, Vec<String>) = named
        .into_iter()
        .partition(|name| [LIBRARY, NOTES].contains(&name.as_str()));
    let has = |word: &str| words.iter().any(|one| one == word);
    Knowledge {
        library: has(LIBRARY),
        notes: has(NOTES),
        paths,
    }
}

fn check_full_path(path: &str) -> Result<(), String> {
    if path.starts_with("~/") || Path::new(path).is_absolute() {
        return Ok(());
    }
    Err(format!("{path:?} must start with ~/ or /."))
}

pub fn yours(home: &Path) -> Vec<DefinitionFile<Bot>> {
    let mut files = super::your_files(home, &BOTS);
    refuse_what_yours_cant_have(home, &mut files);
    files
}

pub fn in_a_repo(home: &Path, repo: &Path, own: RepoOrFolder) -> Vec<DefinitionFile<Bot>> {
    let mut files = super::repo_files(repo, own, &BOTS);
    if !files.is_empty() {
        refuse_what_a_repo_bot_cant_have(home, (repo, own), &mut files);
    }
    files
}

pub fn read_as(
    home: &Path,
    repo: Option<(&Path, RepoOrFolder)>,
    path: &Path,
    text: &str,
) -> Result<Bot, FileError> {
    let mut file = [DefinitionFile {
        name: name::of_file(path),
        path: path.to_path_buf(),
        read: parse(path, text),
    }];
    match repo {
        Some(repo) => refuse_what_a_repo_bot_cant_have(home, repo, &mut file),
        None => refuse_what_yours_cant_have(home, &mut file),
    }
    let [file] = file;
    file.read
}

fn refuse_what_yours_cant_have(home: &Path, files: &mut [DefinitionFile<Bot>]) {
    refuse_loops_it_cant_run(files, &everywhere(home));
    refuse_where(files, "knowledge:", |bot| {
        let mut paths = bot.knowledge.paths.iter();
        paths.find_map(|path| check_full_path(path).err())
    });
}

fn refuse_what_a_repo_bot_cant_have(
    home: &Path,
    (repo, own): (&Path, RepoOrFolder),
    files: &mut [DefinitionFile<Bot>],
) {
    let mut loops = everywhere(home);
    come_first(&mut loops, super::repo_files(repo, own, &LOOPS));
    refuse_loops_it_cant_run(files, &loops);
    refuse_where(files, "repos:", |bot| {
        let why = "A repo bot works in its own repo. Remove repos.";
        (!bot.repos.is_empty()).then(|| why.to_string())
    });
    refuse_where(files, "knowledge:", |bot| {
        let mut paths = bot.knowledge.paths.iter();
        let outside = paths.find(|path| !stays_inside(Path::new(path)))?;
        Some(format!(
            "{outside:?} isn't in the repo. Use a path from the repo's root, like docs/runbooks."
        ))
    });
}

pub fn why_no_bot_can_run(name: &str, fields: &LoopFields) -> Option<String> {
    let waits_for_you = |entry: &LoopEntry| matches!(entry, LoopEntry::CheckGate { .. });
    let waits = fields.entries.iter().any(waits_for_you);
    waits.then(|| {
        format!("The {name} loop has a check that only you can pass, so a bot can't run it.")
    })
}

type Loops = BTreeMap<String, Option<LoopFields>>;

fn everywhere(home: &Path) -> Loops {
    let shipped = shipped_loops().into_iter();
    let mut loops = shipped.map(|own| (own.name, Some(own.fields))).collect();
    come_first(&mut loops, super::your_files(home, &LOOPS));
    loops
}

fn come_first(loops: &mut Loops, files: Vec<DefinitionFile<Loop>>) {
    for file in files {
        match file.read {
            Ok(read) => {
                loops.insert(file.name, Some(read.fields));
            }
            Err(_) => {
                loops.entry(file.name).or_insert(None);
            }
        }
    }
}

fn refuse_loops_it_cant_run(files: &mut [DefinitionFile<Bot>], loops: &Loops) {
    refuse_where(files, "loop:", |bot| {
        let name = bot.loop_name.as_ref()?;
        match loops.get(name) {
            Some(Some(fields)) => why_no_bot_can_run(name, fields),
            Some(None) => None,
            None => Some(format!("No loop is named {name}.")),
        }
    });
}

fn refuse_where(
    files: &mut [DefinitionFile<Bot>],
    field: &str,
    why: impl Fn(&Bot) -> Option<String>,
) {
    for file in files {
        if let Some(message) = file.read.as_ref().ok().and_then(&why) {
            file.read = Err(error_at(&file.path, field, message));
        }
    }
}

#[cfg(test)]
mod tests;
