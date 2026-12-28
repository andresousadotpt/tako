use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use globset::Glob;
use tako_protocol::arm::ArmId;
use tako_protocol::diff::FileDiff;
use tako_protocol::storage::RepoId;
use tako_redact::redact;

use super::record::TaskRun;
use crate::arms::place::Place;
use crate::copies::listing::often_holds_secrets;
use crate::daemon::Daemon;
use crate::diff_methods;
use crate::git::changes::Change;
use crate::rule_methods::agent_may_read;
use crate::worktrees::handoffs;
use crate::worktrees::live;
use crate::worktrees::target::{Target, target_in};

const MOST_BYTES: usize = 4 * 1024 * 1024;
const HIDDEN: &str = "tako left this file out, because it can hold secrets or a rule hides it.";
const NO_TEXT: &str = "This file has no text to show.";
const CANT_READ: &str = "tako can't read the changes in this file.";
const TOO_MUCH: &str = "The diff is too long. Read the rest in the files themselves.";

pub type ChangedFiles = BTreeMap<RepoId, Vec<String>>;

#[derive(Debug)]
pub struct Diff {
    repo: RepoId,
    place: Place,
    text: String,
}

pub async fn changed_files(daemon: &Daemon, run: &TaskRun) -> ChangedFiles {
    let mut changed = ChangedFiles::new();
    for (repo, place) in &run.places {
        let files = match target_of(daemon, run, place) {
            Some(target) => files_in(daemon, &target).await,
            None => Vec::new(),
        };
        changed.insert(repo.clone(), files);
    }
    changed
}

pub async fn changes(daemon: &Daemon, run: &TaskRun) -> BTreeMap<RepoId, Vec<Change>> {
    let mut changed = BTreeMap::new();
    for (repo, place) in &run.places {
        let Some(target) = target_of(daemon, run, place) else {
            continue;
        };
        let changes = live::changes(daemon, &target)
            .await
            .inspect_err(|error| tracing::warn!(%error, "can't read what a loop changed"));
        changed.insert(repo.clone(), changes.unwrap_or_default());
    }
    changed
}

pub fn matches(patterns: &[String], files: &[String]) -> bool {
    patterns.iter().any(|pattern| {
        let glob = Glob::new(pattern).map(|glob| glob.compile_matcher());
        glob.is_ok_and(|glob| files.iter().any(|file| glob.is_match(file)))
    })
}

pub async fn diffs(daemon: &Arc<Daemon>, run: &TaskRun) -> Vec<Diff> {
    let mut diffs = Vec::new();
    for (repo, place) in &run.places {
        let Some(target) = target_of(daemon, run, place) else {
            continue;
        };
        let files = files_in(daemon, &target).await;
        if files.is_empty() {
            continue;
        }
        let text = diff_of(daemon, &target, files).await;
        if let Some(worktree) = place.worktree()
            && let Err(error) = handoffs::save_changes(&worktree.worktree, &text)
        {
            tracing::warn!(%error, repo = repo.0, "can't save the diff for the next arms");
            continue;
        }
        diffs.push(Diff {
            repo: repo.clone(),
            place: place.clone(),
            text,
        });
    }
    diffs
}

pub fn names_for(
    daemon: &Daemon,
    diffs: &[Diff],
    arm: &ArmId,
    works_in: Option<&RepoId>,
) -> Vec<String> {
    let temp = daemon.config().arm_temp.join(&arm.0);
    let name = |diff: &Diff| match diff.place.worktree() {
        Some(_) if works_in == Some(&diff.repo) => Some(handoffs::CHANGES_FILE.to_string()),
        Some(worktree) => Some(shown(&worktree.worktree.join(handoffs::CHANGES_FILE))),
        None => handoffs::save_changes_in_temp(&temp, &diff.text)
            .inspect_err(|error| tracing::warn!(%error, "can't save the diff for an arm"))
            .ok(),
    };
    diffs.iter().filter_map(name).collect()
}

fn target_of(daemon: &Daemon, run: &TaskRun, place: &Place) -> Option<Target> {
    target_in(&daemon.session_file(&run.session).ok()?, place.folder())
}

async fn files_in(daemon: &Daemon, target: &Target) -> Vec<String> {
    live::changed_paths(daemon, target)
        .await
        .unwrap_or_else(|error| {
            tracing::warn!(%error, "can't read what a loop changed");
            Vec::new()
        })
}

async fn diff_of(daemon: &Arc<Daemon>, target: &Target, files: Vec<String>) -> String {
    let mut text = String::new();
    for path in files {
        if text.len() > MOST_BYTES {
            text.push_str(TOO_MUCH);
            text.push('\n');
            break;
        }
        text.push_str(&file_text(daemon, target, path).await);
    }
    redact(&text, &daemon.secret_values())
}

async fn file_text(daemon: &Arc<Daemon>, target: &Target, path: String) -> String {
    let full: PathBuf = target.worktree.join(&path);
    let folders = daemon
        .session_file(&target.session)
        .map(|file| file.folders.clone())
        .unwrap_or_default();
    if often_holds_secrets(&full) || !agent_may_read(daemon, &target.worktree, &folders, [&full]) {
        return without_patch(&path, HIDDEN);
    }
    match diff_methods::of_file(daemon, target.clone(), path.clone()).await {
        Ok(FileDiff { patch, .. }) if !patch.is_empty() => with_a_line_end(patch),
        Ok(_) => without_patch(&path, NO_TEXT),
        Err(_) => without_patch(&path, CANT_READ),
    }
}

fn without_patch(path: &str, why: &str) -> String {
    format!("{path}: {why}\n")
}

fn with_a_line_end(mut patch: String) -> String {
    if !patch.ends_with('\n') {
        patch.push('\n');
    }
    patch
}

fn shown(path: &Path) -> String {
    path.display().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pattern_picks_an_arm_by_the_files_that_changed() {
        let changed = ["db/migrations/7.sql".to_string(), "src/lib.rs".to_string()];
        let is_for = |pattern: &str| matches(&[pattern.to_string()], &changed);

        assert!(is_for("db/migrations/**"));
        assert!(is_for("**/*.rs"));
        assert!(!is_for("site/**"));
        assert!(!matches(&["**".to_string()], &[]));
    }
}
