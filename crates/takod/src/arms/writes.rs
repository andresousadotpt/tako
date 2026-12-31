use std::fs;
use std::io;
use std::iter;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;

use futures::future::OptionFuture;
use tako_protocol::RpcError;
use tako_protocol::arm::{ArmId, WritesInYourFolderUpdate};
use tako_protocol::storage::RepoId;
use tako_protocol::types::SessionId;

use super::attach::arm_works;
use super::first_write;
use super::place::Place;
use super::write_lock::{WriteLock, Writer, share_files};
use crate::activity::turn_lines::{TurnLines, WorktreeAtStart};
use crate::config::ReadsTheWorktree;
use crate::copies::yours::Turn;
use crate::copies::{CantSave, Copies, Save};
use crate::daemon::Daemon;
use crate::error::without_code;
use crate::git::GitError;
use crate::git::changes::{self, Change};
use crate::learner::events::ShippedBy;
use crate::learner::shipped;
use crate::scratch;

type Reading = Pin<Box<dyn Future<Output = Option<WorktreeAtStart>> + Send>>;

pub struct WritingTurn {
    pub daemon: Arc<Daemon>,
    pub session: SessionId,
    pub arm: ArmId,
    pub place: Place,
    pub other_plain_folders: Vec<PathBuf>,
}

pub struct Writes {
    daemon: Arc<Daemon>,
    session: SessionId,
    arm: ArmId,
    _lock: WriteLock,
    copies: Vec<SavedBefore>,
    worktree: Option<Reading>,
}

pub struct SavedBefore {
    folder: PathBuf,
    copies: Arc<Copies>,
    save: Save,
}

#[derive(Clone, Copy)]
pub struct TurnIn<'a> {
    pub daemon: &'a Daemon,
    pub session: &'a SessionId,
    pub arm: &'a ArmId,
    pub folder: &'a Path,
}

#[derive(Debug, Default)]
pub struct SavedAfter {
    pub changed: Vec<PathBuf>,
    pub lines: TurnLines,
    pub problem: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotStarted {
    HoldsTooMuch(PathBuf),
    CantSave(String),
}

impl WritingTurn {
    pub async fn start(self) -> Result<Writes, NotStarted> {
        self.make_its_scratch_folder_again_if_gone()?;
        let locks = self.daemon.arms().write_locks();
        let tell = |ahead| super::waits_for(&self.daemon, &self.arm, ahead);
        let lock = locks.take(self.real_folders(), &self.arm, tell).await;
        let mut copies = Vec::new();
        for folder in self.plain_folders() {
            copies.push(self.turn_in(folder).save_before().await?);
        }
        for saved in &copies {
            self.turn_in(&saved.folder).remember(saved);
        }
        if let Some(folder) = self.place.your_folder() {
            say_it_writes_in(&self.daemon, &self.session, &self.arm, folder);
        }
        let worktree = match self.read_the_worktree() {
            Some(reading) => Some(self.waited_for_if_asked(reading).await),
            None => None,
        };
        Ok(Writes {
            daemon: self.daemon,
            session: self.session,
            arm: self.arm,
            _lock: lock,
            copies,
            worktree,
        })
    }

    fn read_the_worktree(&self) -> Option<Reading> {
        let worktree = self.place.worktree()?.worktree.clone();
        let daemon = Arc::clone(&self.daemon);
        let reading = tokio::spawn(worktree_at_start(daemon, worktree));
        Some(Box::pin(async { reading.await.ok().flatten() }))
    }

    async fn waited_for_if_asked(&self, reading: Reading) -> Reading {
        match self.daemon.config().reads_the_worktree {
            ReadsTheWorktree::WhileTheAgentStarts => reading,
            ReadsTheWorktree::BeforeThePrompt => Box::pin(std::future::ready(reading.await)),
        }
    }

    fn make_its_scratch_folder_again_if_gone(&self) -> Result<(), NotStarted> {
        let home = &self.daemon.config().home;
        let Ok(file) = self.daemon.session_file(&self.session) else {
            return Ok(());
        };
        scratch::make_again_if_gone(home, &file).map_err(|error| {
            let folder = scratch::folder_of(home, &self.session);
            not_started(home, &folder, CantSave::from(error))
        })
    }

    fn turn_in<'a>(&'a self, folder: &'a Path) -> TurnIn<'a> {
        TurnIn {
            daemon: &self.daemon,
            session: &self.session,
            arm: &self.arm,
            folder,
        }
    }

    fn real_folders(&self) -> Vec<PathBuf> {
        let others = self.other_plain_folders.iter().map(PathBuf::as_path);
        iter::once(self.place.folder())
            .chain(others)
            .map(real)
            .collect()
    }

    fn plain_folders(&self) -> impl Iterator<Item = &Path> {
        let others = self.other_plain_folders.iter().map(PathBuf::as_path);
        self.place.your_folder().into_iter().chain(others)
    }
}

impl Writes {
    pub async fn end(mut self) -> SavedAfter {
        let mut after = SavedAfter::default();
        for saved in &self.copies {
            let turn = TurnIn {
                daemon: &self.daemon,
                session: &self.session,
                arm: &self.arm,
                folder: &saved.folder,
            };
            match turn.save_after(saved.commit()).await {
                Ok(Some(changes)) => {
                    self.say_it_shipped(&saved.folder, &changes);
                    after.changed.push(saved.folder.clone());
                    after.lines.add(self.repo_in(&saved.folder), changes);
                }
                Ok(None) => {}
                Err(problem) => {
                    after.problem.get_or_insert(problem);
                }
            }
        }
        let reading = self.worktree.take();
        if let Some(worktree) = OptionFuture::from(reading).await.flatten() {
            let folder = worktree.folder().to_path_buf();
            after
                .lines
                .add(self.repo_in(&folder), changes_in(worktree).await);
        }
        after
    }

    fn say_it_shipped(&self, folder: &Path, changes: &[Change]) {
        let is_scratch = scratch::holds(&self.daemon.config().home, folder);
        if let Some(repo) = self.repo_in(folder).filter(|_| !is_scratch) {
            let by = ShippedBy::YourFolder;
            shipped::shipped(
                &self.daemon,
                &self.session,
                (&repo, Some(&self.arm)),
                changes,
                by,
            );
        }
    }

    fn repo_in(&self, folder: &Path) -> Option<RepoId> {
        let file = self.daemon.session_file(&self.session).ok()?;
        file.repo_in(folder).cloned()
    }
}

async fn worktree_at_start(daemon: Arc<Daemon>, worktree: PathBuf) -> Option<WorktreeAtStart> {
    let git = daemon.git().await;
    let read = tokio::task::spawn_blocking(move || WorktreeAtStart::read(&git, &worktree));
    read.await
        .ok()?
        .inspect_err(|error| tracing::warn!(%error, "can't count the lines of a turn"))
        .ok()
}

async fn changes_in(worktree: WorktreeAtStart) -> Vec<Change> {
    let counted = tokio::task::spawn_blocking(move || worktree.changes_since()).await;
    counted.map_or_else(|_| Vec::new(), or_none)
}

fn or_none(counted: Result<Vec<Change>, GitError>) -> Vec<Change> {
    counted.unwrap_or_else(|error| {
        tracing::warn!(%error, "can't count the lines of a turn");
        Vec::new()
    })
}

impl SavedBefore {
    pub fn commit(&self) -> &str {
        &self.save.commit
    }
}

impl TurnIn<'_> {
    fn home(&self) -> &Path {
        &self.daemon.config().home
    }

    pub async fn save_before(&self) -> Result<SavedBefore, NotStarted> {
        let (copies, save) = self
            .save()
            .await
            .map_err(|error| not_started(self.home(), self.folder, error))?;
        Ok(SavedBefore {
            folder: self.folder.to_path_buf(),
            copies,
            save,
        })
    }

    pub fn remember(&self, saved: &SavedBefore) {
        let is_the_first = self
            .daemon
            .session_file(self.session)
            .is_ok_and(|file| file.first_write_in(self.folder).is_none());
        if is_the_first {
            saved.copies.keep_as_the_base(&saved.save);
        }
        let commit = saved.commit();
        first_write::remember(self.daemon, self.session, self.arm, self.folder, commit);
    }

    pub async fn save_after(&self, before: &str) -> Result<Option<Vec<Change>>, String> {
        let (copies, after) = self.save().await.map_err(|error| {
            let problem = message(self.home(), self.folder, &error);
            tracing::warn!(problem, "can't save the copy after a turn");
            problem
        })?;
        if after.commit == before {
            return Ok(None);
        }
        self.keep_yours(&copies, before, &after.commit).await;
        first_write::arm_wrote(
            self.daemon,
            self.session,
            self.arm,
            self.folder,
            &after.commit,
        );
        Ok(Some(self.changes(copies, before, after.commit).await))
    }

    async fn changes(&self, copies: Arc<Copies>, before: &str, after: String) -> Vec<Change> {
        let (folder, before) = (self.folder.to_path_buf(), before.to_string());
        let count = move || changes::between(copies.git(), &folder, &before, &after);
        let counted = tokio::task::spawn_blocking(count).await;
        counted.map_or_else(|_| Vec::new(), or_none)
    }

    async fn save(&self) -> Result<(Arc<Copies>, Save), CantSave> {
        let git = self.daemon.git().await;
        let copies = self
            .daemon
            .copies()
            .of(&git, self.home(), self.session, self.folder)?;
        let saved = save(&copies).await?;
        first_write::start_again_after(self.daemon, self.session, self.folder, &saved);
        Ok((copies, saved))
    }

    async fn keep_yours(&self, copies: &Arc<Copies>, before: &str, after: &str) {
        let file = self.daemon.session_file(self.session).ok();
        let first = file.and_then(|file| file.first_write_in(self.folder).cloned());
        let Some(first) = first else {
            return;
        };
        let copies = Arc::clone(copies);
        let (before, after) = (before.to_string(), after.to_string());
        let kept = tokio::task::spawn_blocking(move || {
            let turn = Turn {
                before: &before,
                after: &after,
            };
            copies.keep_yours(first.written(), turn)
        });
        let kept = kept.await;
        let kept = kept.unwrap_or_else(|error| Err(CantSave::from(io::Error::from(error))));
        if let Err(error) = kept {
            tracing::warn!(
                ?error,
                "can't keep which files are yours, so undo asks for each one"
            );
        }
    }
}

pub fn lock_now(daemon: &Daemon, folder: &Path, writer: Writer) -> Result<WriteLock, RpcError> {
    let locks = daemon.arms().write_locks();
    let ahead = match locks.take_now(vec![real(folder)], writer) {
        Ok(lock) => return Ok(lock),
        Err(ahead) => ahead,
    };
    match ahead {
        Writer::Undo => Err(RpcError::undo_runs()),
        Writer::NewRepo => Err(RpcError::a_repo_is_made()),
        Writer::SaveAsAFolder => Err(RpcError::a_save_runs()),
        Writer::Arm(arm) => {
            daemon.arms().refuse_attached(&arm)?;
            Err(arm_works(&arm))
        }
    }
}

pub fn lock_again(daemon: &Daemon, folder: &Path, arm: &ArmId) -> WriteLock {
    let locks = daemon.arms().write_locks();
    locks.get_in_line(vec![real(folder)], Writer::Arm(arm.clone()))
}

pub fn lock_for_you(daemon: &Daemon, folder: &Path, writer: Writer) -> Result<WriteLock, RpcError> {
    let real = real(folder);
    let lock = lock_now(daemon, folder, writer)?;
    for (arm, folders) in daemon.arms_and_their_folders() {
        if folders
            .iter()
            .any(|other| share_files(&real, &self::real(other)))
        {
            daemon.arms().refuse_attached(&arm)?;
        }
    }
    Ok(lock)
}

fn real(folder: &Path) -> PathBuf {
    fs::canonicalize(folder).unwrap_or_else(|_| folder.to_path_buf())
}

pub fn say_it_writes_in(daemon: &Daemon, session: &SessionId, arm: &ArmId, folder: &Path) {
    let home = &daemon.config().home;
    let has_no_need = daemon.session_file(session).is_ok_and(|file| {
        let is_scratch = scratch::own_folder(home, &file).is_some_and(|own| own == folder);
        let first = file.first_write_in(folder);
        is_scratch || first.is_some_and(|first| first.is_said)
    });
    if has_no_need {
        return;
    }
    daemon.change_session(session, |file| {
        if let Some(first) = file.first_write_in_mut(folder) {
            first.is_said = true;
        }
    });
    let line = WritesInYourFolderUpdate {
        arm: arm.clone(),
        folder: folder.to_path_buf(),
    };
    super::add_line(daemon, arm, line.to_update());
}

async fn save(copies: &Arc<Copies>) -> Result<Save, CantSave> {
    let copies = Arc::clone(copies);
    let saved = tokio::task::spawn_blocking(move || copies.save()).await;
    saved.unwrap_or_else(|error| Err(CantSave::from(io::Error::from(error))))
}

fn not_started(home: &Path, folder: &Path, error: CantSave) -> NotStarted {
    match error {
        CantSave::HoldsTooMuch => NotStarted::HoldsTooMuch(folder.to_path_buf()),
        CantSave::Failed(_) => NotStarted::CantSave(message(home, folder, &error)),
    }
}

pub fn message(home: &Path, folder: &Path, error: &CantSave) -> String {
    let name = scratch::name_in_a_sentence(home, folder);
    let reason = match error {
        CantSave::HoldsTooMuch => "it holds too much".to_string(),
        CantSave::Failed(GitError::Io(error) | GitError::Files(error)) => without_code(error),
        CantSave::Failed(error) => error.to_string().trim().to_string(),
    };
    format!("tako couldn't save a copy of {name}: {reason}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_save_that_fails_says_the_folder_and_the_reason() {
        let home = Path::new("/home/.tako");
        for (folder, name) in [
            ("/code/course", "course"),
            ("/home/.tako/scratch/session", "the scratch folder"),
        ] {
            let full = CantSave::from(io::Error::from_raw_os_error(28));
            let message = format!("tako couldn't save a copy of {name}: No space left on device");
            let not_started = not_started(home, Path::new(folder), full);
            assert_eq!(not_started, NotStarted::CantSave(message));
        }
        assert_eq!(
            not_started(home, Path::new("/code/course"), CantSave::HoldsTooMuch),
            NotStarted::HoldsTooMuch(PathBuf::from("/code/course"))
        );
    }
}
