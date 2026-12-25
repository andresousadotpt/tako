use std::fs;
use std::io;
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
}

pub struct Writes {
    _lock: WriteLock,
    copies: Option<FolderCopies>,
}

struct FolderCopies {
    folder: PathBuf,
    copies: Arc<Copies>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotStarted {
    HoldsTooMuch,
    CantSave(String),
}

impl WritingTurn {
    pub async fn start(self) -> Result<Writes, NotStarted> {
        let folder = self.place.folder();
        let real = fs::canonicalize(folder).unwrap_or_else(|_| folder.to_path_buf());
        let locks = self.daemon.arms().write_locks();
        let tell = |ahead| super::waits_for(&self.daemon, &self.arm, ahead);
        let lock = locks.take(&real, &self.arm, tell).await;
        let copies = match self.place.your_folder() {
            Some(folder) => Some(self.save_a_copy(folder).await?),
            None => None,
        };
        Ok(Writes {
            _lock: lock,
            copies,
        })
    }

    async fn save_a_copy(&self, folder: &Path) -> Result<FolderCopies, NotStarted> {
        let git = self.daemon.git().await;
        let home = &self.daemon.config().home;
        let copies = self
            .daemon
            .copies()
            .of(&git, home, &self.session, folder)
            .map_err(|error| not_started(folder, CantSave::from(error)))?;
        let copies = FolderCopies {
            folder: folder.to_path_buf(),
            copies,
        };
        let commit = copies
            .save()
            .await
            .map_err(|error| not_started(folder, error))?;
        self.remember_the_first_write(folder, commit);
        Ok(copies)
    }

    fn remember_the_first_write(&self, folder: &Path, commit: String) {
        let is_known = self
            .daemon
            .session_file(&self.session)
            .is_ok_and(|file| file.first_write_in(folder).is_some());
        if is_known {
            return;
        }
        let first = FirstWrite {
            folder: folder.to_path_buf(),
            arm: self.arm.clone(),
            commit,
            at: timestamp::now(),
        };
        self.daemon
            .change_session(&self.session, |file| file.first_writes.push(first));
        let line = WritesInYourFolderUpdate {
            arm: self.arm.clone(),
            folder: folder.to_path_buf(),
        };
        super::add_line(&self.daemon, &self.arm, line.to_update());
    }
}

impl Writes {
    pub async fn end(self) -> Option<String> {
        let copies = self.copies.as_ref()?;
        let error = copies.save().await.err()?;
        Some(message(&copies.folder, &error))
    }
}

impl FolderCopies {
    async fn save(&self) -> Result<String, CantSave> {
        let copies = Arc::clone(&self.copies);
        let saved = tokio::task::spawn_blocking(move || copies.save()).await;
        saved
            .unwrap_or_else(|error| Err(CantSave::from(io::Error::from(error))))
            .map(|save| save.commit)
    }
}

fn not_started(folder: &Path, error: CantSave) -> NotStarted {
    match error {
        CantSave::HoldsTooMuch => NotStarted::HoldsTooMuch,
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
            NotStarted::HoldsTooMuch
        );
    }
}
