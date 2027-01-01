use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use globset::Glob;
use tako_protocol::arm::ArmId;
use tako_protocol::diff::FileDiff;
use tako_protocol::storage::RepoId;
use tako_protocol::task::StepId;
use tako_protocol::types::SessionId;
use tako_redact::redact;

use super::prompt::StepChanged;
use super::record::{RunArm, TaskRun};
use crate::arms::place::Place;
use crate::copies::listing::often_holds_secrets;
use crate::daemon::Daemon;
use crate::diff_methods;
use crate::git::changes::Change;
use crate::git::objects;
use crate::rule_methods::agent_may_read;
use crate::worktrees::handoffs::{self, CHANGES_FILE_NAME, INSIDE_THE_FOLDER};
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

#[derive(Debug, Default)]
pub struct Diffs {
    pub of_the_task: Vec<Diff>,
    of_the_steps: Vec<StepDiff>,
}

#[derive(Debug)]
struct StepDiff {
    step: String,
    repo: RepoId,
    worktree: PathBuf,
    file: String,
}

impl Diffs {
    pub fn of_each_step(&self, works_in: Option<&RepoId>) -> Vec<StepChanged<'_>> {
        let named = |diff: &StepDiff| {
            if works_in == Some(&diff.repo) {
                diff.file.clone()
            } else {
                shown(&diff.worktree.join(&diff.file))
            }
        };
        self.of_the_steps
            .iter()
            .map(|diff| StepChanged {
                step: &diff.step,
                file: named(diff),
            })
            .collect()
    }
}

pub async fn diffs_for(daemon: &Arc<Daemon>, run: &TaskRun, stage: &str) -> Diffs {
    Diffs {
        of_the_task: diffs(daemon, run).await,
        of_the_steps: diffs_of_the_steps(daemon, run, stage).await,
    }
}

async fn diffs_of_the_steps(daemon: &Arc<Daemon>, run: &TaskRun, stage: &str) -> Vec<StepDiff> {
    let Some(before) = run.last_stage_with_arms_before(stage) else {
        return Vec::new();
    };
    let mut diffs = Vec::new();
    for arm in run.arms_of(before) {
        if let Some(step) = &arm.own_step
            && let Some(diff) = diff_of_a_step(daemon, run, arm, step).await
        {
            diffs.push(diff);
        }
    }
    diffs
}

async fn diff_of_a_step(
    daemon: &Arc<Daemon>,
    run: &TaskRun,
    arm: &RunArm,
    step: &StepId,
) -> Option<StepDiff> {
    let shared = &run.place_in(&arm.repo)?.worktree()?.worktree;
    let session = daemon.session_file(&run.session).ok()?;
    let own = &session.arm(&arm.arm)?.worktree()?.worktree;
    if own == shared {
        return None;
    }
    let target = target_in(&session, own)?;
    let files = files_in(daemon, &target).await;
    if files.is_empty() {
        return None;
    }
    let text = diff_of(daemon, &target, files).await;
    let name = format!("{}.diff", arm.arm.0);
    handoffs::save_changes(shared, &name, &text)
        .inspect_err(|error| tracing::warn!(%error, "can't save the diff of a step"))
        .ok()?;
    let plan = daemon.task(&run.session)?.plan?;
    let step = plan.steps.into_iter().find(|own| own.step == *step)?;
    Some(StepDiff {
        step: step.text,
        repo: arm.repo.clone(),
        worktree: shared.clone(),
        file: format!("{INSIDE_THE_FOLDER}{name}"),
    })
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
            && let Err(error) = handoffs::save_changes(&worktree.worktree, CHANGES_FILE_NAME, &text)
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
    if is_hidden(daemon, &target.session, &target.worktree, &path) {
        return without_patch(&path, HIDDEN);
    }
    match diff_methods::of_file(daemon, target.clone(), path.clone()).await {
        Ok(FileDiff { patch, .. }) if !patch.is_empty() => with_a_line_end(patch),
        Ok(_) => without_patch(&path, NO_TEXT),
        Err(_) => without_patch(&path, CANT_READ),
    }
}

pub async fn change_to(daemon: &Arc<Daemon>, target: &Target, path: &str) -> Option<String> {
    let diff = diff_methods::of_file(daemon, target.clone(), path.to_string()).await;
    let patch = diff.ok()?.patch;
    (!patch.is_empty()).then_some(patch)
}

fn is_hidden(daemon: &Daemon, session: &SessionId, folder: &Path, path: &str) -> bool {
    let full = &folder.join(path);
    let folders = daemon
        .session_file(session)
        .map(|file| file.folders.clone())
        .unwrap_or_default();
    often_holds_secrets(full) || !agent_may_read(daemon, folder, &folders, [full])
}

pub fn repo_with_line(daemon: &Daemon, run: &TaskRun, path: &str, line: u32) -> Option<RepoId> {
    let mut repos = run.places.iter().map(|(repo, _)| repo);
    let has_it = |repo: &&RepoId| line_of(daemon, run, repo, path, line).is_some();
    repos.find(has_it).cloned()
}

pub fn line_of(
    daemon: &Daemon,
    run: &TaskRun,
    repo: &RepoId,
    path: &str,
    line: u32,
) -> Option<String> {
    line_in(&text_of(daemon, run, repo, path)?, line)
}

pub fn text_of(daemon: &Daemon, run: &TaskRun, repo: &RepoId, path: &str) -> Option<String> {
    let folder = run.place_in(repo)?.folder();
    if is_hidden(daemon, &run.session, folder, path) {
        return None;
    }
    text_in(&folder.join(path))
}

pub struct TextBefore {
    pub commit: String,
    pub text: String,
}

pub async fn text_before(
    daemon: &Daemon,
    run: &TaskRun,
    repo: &RepoId,
    path: &str,
) -> Option<TextBefore> {
    let target = target_of(daemon, run, run.place_in(repo)?)?;
    if is_hidden(daemon, &target.session, &target.worktree, path) {
        return None;
    }
    let git = daemon.git().await;
    let path = path.to_string();
    let read = move || {
        let (folder, commit) = (&target.worktree, target.base);
        let bytes = objects::size(&git, folder, &commit, &path).ok()?;
        if usize::try_from(bytes).is_ok_and(|bytes| bytes > MOST_BYTES) {
            return None;
        }
        let content = objects::content(&git, folder, &commit, &path).ok()?;
        let text = String::from_utf8(content).ok()?;
        Some(TextBefore { commit, text })
    };
    tokio::task::spawn_blocking(read).await.ok()?
}

pub fn text_in(file: &Path) -> Option<String> {
    let about = fs::symlink_metadata(file).ok()?;
    let is_small = usize::try_from(about.len()).is_ok_and(|bytes| bytes <= MOST_BYTES);
    if !about.is_file() || !is_small {
        return None;
    }
    fs::read_to_string(file).ok()
}

fn line_in(text: &str, line: u32) -> Option<String> {
    let at = usize::try_from(line).ok()?.checked_sub(1)?;
    text.lines().nth(at).map(str::to_string)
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
    use std::os::unix::fs::symlink;

    use super::*;

    #[test]
    fn a_line_comes_from_the_file_and_never_from_a_link() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("client.ts");
        fs::write(&file, "one\ntwo\n").unwrap();
        let link = folder.path().join("link.ts");
        symlink(&file, &link).unwrap();

        let line = |file: &Path, line| line_in(&text_in(file)?, line);
        assert_eq!(line(&file, 2).as_deref(), Some("two"));
        assert_eq!(line(&file, 0), None);
        assert_eq!(line(&file, 3), None);
        assert_eq!(line(&link, 2), None);
    }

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
