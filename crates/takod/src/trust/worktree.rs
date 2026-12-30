use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tako_protocol::arm::ArmId;
use tako_protocol::repo_or_folder::RepoOrFolder;
use tako_protocol::storage::RepoId;
use tako_protocol::trust::{ChangeKind, RepoTrust, TrustState};
use tako_protocol::types::SessionId;

use super::change::{self, Compared};
use super::check::{self, Snapshot};
use super::digest::Hashes;
use super::files::{AgentConfig, ConfigFile, Content};
use super::history::{self, History};
use super::record;
use super::shown::FirstLines;
use crate::atomic;
use crate::sessions::SESSIONS;
use crate::yaml;

pub const TRUST_FOLDER: &str = "trust";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArmPlace {
    pub session: SessionId,
    pub folder: PathBuf,
    pub worktree: PathBuf,
    pub repo: RepoId,
    pub agent: AgentConfig,
}

impl ArmPlace {
    fn own(&self) -> RepoOrFolder {
        RepoOrFolder::of(Some(&self.repo))
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorktreeRecord {
    pub files: Hashes,
    pub new: Hashes,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Known {
    pub trusted: Hashes,
    pub before: History,
    pub here: Option<WorktreeRecord>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Look {
    pub snapshot: Snapshot,
    pub known: Known,
    pub failing: Vec<String>,
}

impl Known {
    fn read(home: &Path, place: &ArmPlace) -> Known {
        Known {
            trusted: record::read(home, &place.repo)
                .map(|record| record.files)
                .unwrap_or_default(),
            before: history::read(home, &place.repo),
            here: read(home, &place.session, &place.repo, &place.worktree),
        }
    }

    fn passes(&self, path: &str, hash: &str) -> bool {
        let is = |hashes: &Hashes| hashes.get(path).is_some_and(|known| known == hash);
        let is_from_git = || self.here.as_ref().is_some_and(|here| is(&here.new));
        is(&self.trusted)
            || self.here.as_ref().is_some_and(|here| is(&here.files))
            || (is_from_git() && self.before.has(path, hash))
    }

    fn may_be_gone(&self, path: &str) -> bool {
        let was_never_here = self
            .here
            .as_ref()
            .is_some_and(|here| !here.files.contains_key(path) && !here.new.contains_key(path));
        was_never_here || !self.trusted.contains_key(path)
    }

    fn paths(&self) -> impl Iterator<Item = &String> {
        let here = self
            .here
            .iter()
            .flat_map(|here| here.files.keys().chain(here.new.keys()));
        self.trusted.keys().chain(here)
    }
}

impl Look {
    pub fn passes(&self) -> bool {
        self.failing.is_empty()
    }

    pub fn state(&self) -> TrustState {
        if !self.passes() {
            TrustState::Changed
        } else if self.snapshot.files.is_empty() {
            TrustState::None
        } else {
            TrustState::Trusted
        }
    }
}

pub fn look(home: &Path, place: &ArmPlace) -> Look {
    let snapshot = Snapshot::take_agents_only(&place.worktree, std::slice::from_ref(&place.agent));
    let known = Known::read(home, place);
    let failing = failing(&snapshot, &known, &place.agent);
    Look {
        snapshot,
        known,
        failing,
    }
}

fn failing(snapshot: &Snapshot, known: &Known, agent: &AgentConfig) -> Vec<String> {
    let found = snapshot.files.iter().filter(|file| {
        matches!(file.content, Content::Unreadable(_))
            || !known.passes(&file.path, &snapshot.hashes[&file.path])
    });
    let gone = gone(snapshot, known, agent)
        .into_iter()
        .filter(|path| !known.may_be_gone(path));
    let failing: BTreeSet<String> = found.map(|file| file.path.clone()).chain(gone).collect();
    failing.into_iter().collect()
}

fn gone(snapshot: &Snapshot, known: &Known, agent: &AgentConfig) -> BTreeSet<String> {
    known
        .paths()
        .filter(|path| agent.loads(path) && !snapshot.hashes.contains_key(*path))
        .cloned()
        .collect()
}

pub fn keep_what_passed(home: &Path, place: &ArmPlace, look: &Look) -> io::Result<()> {
    if look.known.here.is_none() && !look.passes() {
        return Ok(());
    }
    keep(home, place, look, |path| {
        !look.failing.iter().any(|failing| failing == path)
    })
}

pub fn trust(home: &Path, place: &ArmPlace, look: &Look) -> io::Result<()> {
    history::add(home, &place.repo, &look.snapshot.files)?;
    keep(home, place, look, |_| true)
}

fn keep(
    home: &Path,
    place: &ArmPlace,
    look: &Look,
    passed: impl Fn(&str) -> bool,
) -> io::Result<()> {
    let before = read(home, &place.session, &place.repo, &place.worktree);
    let mut record = before.clone().unwrap_or_default();
    for (path, hash) in &look.snapshot.hashes {
        if passed(path) {
            record.files.insert(path.clone(), hash.clone());
            record.new.remove(path);
        }
    }
    for path in gone(&look.snapshot, &look.known, &place.agent) {
        if passed(&path) {
            record.files.remove(&path);
            record.new.remove(&path);
        }
    }
    if before.as_ref() == Some(&record) {
        return Ok(());
    }
    write(home, &place.session, &place.repo, &place.worktree, &record)
}

pub fn remember_new(
    home: &Path,
    session: &SessionId,
    repo: &RepoId,
    worktree: &Path,
    agents: &[AgentConfig],
) -> io::Result<()> {
    let snapshot = Snapshot::take_agents_only(worktree, agents);
    let record = WorktreeRecord {
        files: Hashes::new(),
        new: snapshot
            .files
            .iter()
            .filter(|file| !matches!(file.content, Content::Unreadable(_)))
            .map(|file| (file.path.clone(), snapshot.hashes[&file.path].clone()))
            .collect(),
    };
    write(home, session, repo, worktree, &record)
}

pub fn report(home: &Path, arm: &ArmId, place: &ArmPlace, look: &Look) -> RepoTrust {
    let mut first_lines = FirstLines::default();
    RepoTrust {
        folder: place.folder.clone(),
        arm: Some(arm.clone()),
        repo: Some(place.repo.clone()),
        state: look.state(),
        digest: look.snapshot.digest.clone(),
        items: check::items(&look.snapshot, place.own(), &mut first_lines),
        changes: look
            .failing
            .iter()
            .map(|path| first_lines.change(change::change(compared(home, place, look, path))))
            .collect(),
    }
}

pub fn compared<'a>(home: &Path, place: &ArmPlace, look: &'a Look, path: &'a str) -> Compared<'a> {
    let after = look.snapshot.file(path);
    let is_known = look.known.hash_to_compare(path).is_some();
    Compared {
        own: place.own(),
        path,
        agents: vec![place.agent.shown_name.clone()],
        kind: kind(after, is_known),
        before: before(home, &place.repo, &look.known, path),
        after,
    }
}

fn kind(after: Option<&ConfigFile>, is_known: bool) -> ChangeKind {
    match (after, is_known) {
        (None, _) => ChangeKind::Removed,
        (Some(_), true) => ChangeKind::Changed,
        (Some(_), false) => ChangeKind::New,
    }
}

impl Known {
    fn hash_to_compare(&self, path: &str) -> Option<&String> {
        let passed_here = self.here.as_ref().and_then(|here| here.files.get(path));
        passed_here.or_else(|| self.trusted.get(path))
    }
}

fn before(home: &Path, repo: &RepoId, known: &Known, path: &str) -> Option<Vec<u8>> {
    let hash = known.hash_to_compare(path)?;
    history::copy(home, repo, hash).or_else(|| record::trusted_copy(home, repo, path))
}

fn read(
    home: &Path,
    session: &SessionId,
    repo: &RepoId,
    worktree: &Path,
) -> Option<WorktreeRecord> {
    let path = record_path(home, session, repo, worktree)?;
    let text = fs::read_to_string(&path).ok()?;
    yaml::parse(&path, &text)
        .inspect_err(|error| tracing::warn!(?error, "can't read a worktree's trust record"))
        .ok()
}

fn write(
    home: &Path,
    session: &SessionId,
    repo: &RepoId,
    worktree: &Path,
    record: &WorktreeRecord,
) -> io::Result<()> {
    let Some(path) = record_path(home, session, repo, worktree) else {
        return Err(io::Error::other("the worktree has no name"));
    };
    if let Some(folder) = path.parent() {
        record::create_folder(folder)?;
    }
    let text = serde_saphyr::to_string(record).map_err(io::Error::other)?;
    atomic::replace_file(&path, text.as_bytes())
}

fn record_path(
    home: &Path,
    session: &SessionId,
    repo: &RepoId,
    worktree: &Path,
) -> Option<PathBuf> {
    let name = worktree.file_name()?.to_str()?;
    Some(
        home.join(SESSIONS)
            .join(&session.0)
            .join(TRUST_FOLDER)
            .join(&repo.0)
            .join(format!("{name}.yaml")),
    )
}

#[cfg(test)]
mod tests;
