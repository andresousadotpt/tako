use std::io;
use std::path::Path;

use serde_json::Value;
use tako_protocol::language_server::{Language, OffReason, RunIn};
use tako_protocol::storage::{FileError, KeyPath, RepoId};

use crate::repo_settings;
use crate::settings::SetError;
use crate::yaml;

const LANGUAGE_SERVERS: &str = "language_servers";
const RUN_IN: &str = "run_in";
const REPO_CODE: &str = "repo_code";
const PROBLEM: &str = "run_in and repo_code must be off, your_folder, or everywhere.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Choice {
    pub run_in: RunIn,
    pub repo_code: RunIn,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FolderKind {
    YourFolder,
    ScratchFolder,
    ArmsWorktree,
}

impl Choice {
    pub fn allowed_in(self, folder: FolderKind) -> Choice {
        let repo_code = match folder {
            FolderKind::ScratchFolder => RunIn::Off,
            FolderKind::YourFolder | FolderKind::ArmsWorktree => self.repo_code,
        };
        Choice { repo_code, ..self }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facts {
    pub is_trusted: bool,
    pub choice: Option<Choice>,
    pub folder: FolderKind,
    pub needs_repo_code: Option<NeedsRepoCode>,
    pub not_accepted: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NeedsRepoCode {
    pub reason: OffReason,
    pub file: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    MayRun { repo_code: bool },
    Ask,
    Off(OffReason),
    NeedsRepoCode(NeedsRepoCode),
    Changed { path: String },
}

pub fn verdict(facts: &Facts) -> Verdict {
    if !facts.is_trusted {
        return Verdict::Off(OffReason::Untrusted);
    }
    let Some(choice) = facts.choice else {
        return Verdict::Ask;
    };
    let choice = choice.allowed_in(facts.folder);
    if choice.run_in == RunIn::Off {
        return Verdict::Off(OffReason::YourChoice);
    }
    if !covers(choice.run_in, facts.folder) {
        return Verdict::Off(OffReason::ArmsWorktree);
    }
    let repo_code = covers(choice.repo_code, facts.folder);
    if let Some(needs_repo_code) = &facts.needs_repo_code
        && !repo_code
    {
        return Verdict::NeedsRepoCode(needs_repo_code.clone());
    }
    match &facts.not_accepted {
        Some(path) => Verdict::Changed { path: path.clone() },
        None => Verdict::MayRun { repo_code },
    }
}

fn covers(chosen: RunIn, folder: FolderKind) -> bool {
    match folder {
        FolderKind::YourFolder | FolderKind::ScratchFolder => chosen >= RunIn::YourFolder,
        FolderKind::ArmsWorktree => chosen == RunIn::Everywhere,
    }
}

pub fn read(home: &Path, repo: &RepoId, language: Language) -> Result<Option<Choice>, FileError> {
    let (path, values) = repo_settings::read(home, repo)?;
    chosen_in(&values, language).ok_or_else(|| yaml::file_error(&path, PROBLEM))
}

fn chosen_in(values: &Value, language: Language) -> Option<Option<Choice>> {
    let chosen = &values[LANGUAGE_SERVERS][key(language)];
    let (run_in, repo_code) = (scope(&chosen[RUN_IN])?, scope(&chosen[REPO_CODE])?);
    Some(run_in.map(|run_in| Choice {
        run_in,
        repo_code: repo_code.unwrap_or_default().min(run_in),
    }))
}

fn scope(value: &Value) -> Option<Option<RunIn>> {
    match value {
        Value::Bool(false) => Some(Some(RunIn::Off)),
        value => serde_json::from_value(value.clone()).ok(),
    }
}

pub fn write(
    home: &Path,
    repo: &RepoId,
    language: Language,
    choice: Choice,
) -> Result<(), SetError> {
    repo_settings::write(home, repo, &changes_to(language, choice)?)
}

pub fn write_over(
    home: &Path,
    repo: &RepoId,
    language: Language,
    shown: Choice,
    choice: Choice,
) -> Result<(), SetError> {
    let changes = changes_to(language, choice)?;
    repo_settings::write_when(home, repo, &changes, |values| {
        if chosen_in(values, language) == Some(Some(shown)) {
            return Ok(());
        }
        Err(SetError::Conflict {
            file_value: values[LANGUAGE_SERVERS][key(language)].clone(),
        })
    })
}

fn changes_to(language: Language, choice: Choice) -> Result<[(KeyPath, Value); 2], SetError> {
    let change = |name: &str, chosen: RunIn| {
        let key = [LANGUAGE_SERVERS, key(language), name].map(str::to_string);
        serde_json::to_value(chosen)
            .map(|value: Value| (key.to_vec(), value))
            .map_err(|error| SetError::Write(io::Error::other(error)))
    };
    Ok([
        change(RUN_IN, choice.run_in)?,
        change(REPO_CODE, choice.repo_code)?,
    ])
}

fn key(language: Language) -> &'static str {
    match language {
        Language::Rust => "rust",
        Language::Typescript => "typescript",
    }
}

#[cfg(test)]
mod tests;
