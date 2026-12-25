use std::fs;
use std::io;
use std::iter;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use tako_protocol::arm::{ArmId, WritesInYourFolderUpdate};
use tako_protocol::types::SessionId;

use super::place::Place;
use super::write_lock::WriteLock;
use crate::copies::{CantSave, Copies};
use crate::daemon::Daemon;
use crate::error::without_code;
use crate::git::GitError;
use crate::sessions::file::FirstWrite;
use crate::timestamp;

pub struct WritingTurn {
    pub daemon: Arc<Daemon>,
    pub session: SessionId,
    pub arm: ArmId,
    pub place: Place,
    pub other_plain_folders: Vec<PathBuf>,
}

pub struct Writes {
    _lock: WriteLock,
    copies: Vec<FolderCopies>,
}

struct FolderCopies {
    folder: PathBuf,
    copies: Arc<Copies>,
    before: String,
}

#[derive(Debug, Default)]
pub struct SavedAfter {
    pub changed: Vec<PathBuf>,
    pub problem: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotStarted {
    HoldsTooMuch(PathBuf),
    CantSave(String),
}

impl WritingTurn {
    pub async fn start(self) -> Result<Writes, NotStarted> {
        let locks = self.daemon.arms().write_locks();
        let tell = |ahead| super::waits_for(&self.daemon, &self.arm, ahead);
        let lock = locks.take(self.real_folders(), &self.arm, tell).await;
        let mut copies = Vec::new();
        for folder in self.plain_folders() {
            copies.push(self.save_a_copy(folder).await?);
        }
        for saved in &copies {
            self.remember_the_first_write(saved);
        }
        if let Some(folder) = self.place.your_folder() {
            say_it_writes_in(&self.daemon, &self.session, &self.arm, folder);
        }
        Ok(Writes {
            _lock: lock,
            copies,
        })
    }

    fn real_folders(&self) -> Vec<PathBuf> {
        let others = self.other_plain_folders.iter().map(PathBuf::as_path);
        iter::once(self.place.folder())
            .chain(others)
            .map(|folder| fs::canonicalize(folder).unwrap_or_else(|_| folder.to_path_buf()))
            .collect()
    }

    fn plain_folders(&self) -> impl Iterator<Item = &Path> {
        let others = self.other_plain_folders.iter().map(PathBuf::as_path);
        self.place.your_folder().into_iter().chain(others)
    }

    async fn save_a_copy(&self, folder: &Path) -> Result<FolderCopies, NotStarted> {
        let git = self.daemon.git().await;
        let home = &self.daemon.config().home;
        let copies = self
            .daemon
            .copies()
            .of(&git, home, &self.session, folder)
            .map_err(|error| not_started(folder, CantSave::from(error)))?;
        let before = save(&copies)
            .await
            .map_err(|error| not_started(folder, error))?;
        Ok(FolderCopies {
            folder: folder.to_path_buf(),
            copies,
            before,
        })
    }

    fn remember_the_first_write(&self, saved: &FolderCopies) {
        let is_known = self
            .daemon
            .session_file(&self.session)
            .is_ok_and(|file| file.first_write_in(&saved.folder).is_some());
        if is_known {
            return;
        }
        let first = FirstWrite {
            folder: saved.folder.clone(),
            arm: self.arm.clone(),
            commit: saved.before.clone(),
            at: timestamp::now(),
            is_said: false,
        };
        self.daemon
            .change_session(&self.session, |file| file.first_writes.push(first));
    }
}

impl Writes {
    pub async fn end(self) -> SavedAfter {
        let mut after = SavedAfter::default();
        for saved in &self.copies {
            match save(&saved.copies).await {
                Ok(commit) if commit == saved.before => {}
                Ok(_) => after.changed.push(saved.folder.clone()),
                Err(error) => {
                    let problem = message(&saved.folder, &error);
                    tracing::warn!(problem, "can't save the copy after a turn");
                    after.problem.get_or_insert(problem);
                }
            }
        }
        after
    }
}

pub fn say_it_writes_in(daemon: &Daemon, session: &SessionId, arm: &ArmId, folder: &Path) {
    let is_said = daemon.session_file(session).is_ok_and(|file| {
        file.first_write_in(folder)
            .is_some_and(|first| first.is_said)
    });
    if is_said {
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

async fn save(copies: &Arc<Copies>) -> Result<String, CantSave> {
    let copies = Arc::clone(copies);
    let saved = tokio::task::spawn_blocking(move || copies.save()).await;
    saved
        .unwrap_or_else(|error| Err(CantSave::from(io::Error::from(error))))
        .map(|save| save.commit)
}

fn not_started(folder: &Path, error: CantSave) -> NotStarted {
    match error {
        CantSave::HoldsTooMuch => NotStarted::HoldsTooMuch(folder.to_path_buf()),
        CantSave::Failed(_) => NotStarted::CantSave(message(folder, &error)),
    }
}

fn message(folder: &Path, error: &CantSave) -> String {
    let name = folder.file_name().unwrap_or(folder.as_os_str());
    let reason = match error {
        CantSave::HoldsTooMuch => "it holds too much".to_string(),
        CantSave::Failed(GitError::Io(error) | GitError::Files(error)) => without_code(error),
        CantSave::Failed(error) => error.to_string().trim().to_string(),
    };
    format!(
        "tako couldn't save a copy of {}: {reason}",
        name.to_string_lossy()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_save_that_fails_says_the_folder_and_the_reason() {
        let full = CantSave::from(io::Error::from_raw_os_error(28));
        assert_eq!(
            not_started(Path::new("/code/course"), full),
            NotStarted::CantSave(
                "tako couldn't save a copy of course: No space left on device".to_string()
            )
        );
        assert_eq!(
            not_started(Path::new("/code/course"), CantSave::HoldsTooMuch),
            NotStarted::HoldsTooMuch(PathBuf::from("/code/course"))
        );
    }
}
