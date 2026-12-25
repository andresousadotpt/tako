mod index;
mod listing;
mod store;

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use tako_protocol::types::SessionId;

use self::listing::Listing;
pub use self::listing::{LeftOut, Limits, WhyLeftOut};
use self::store::Store;
use crate::git::{Git, GitError};
use crate::sessions::SESSIONS;

const COPIES: &str = "copies";

#[derive(Debug)]
pub struct Copies {
    folder: PathBuf,
    store: Store,
    limits: Limits,
    one_save_at_a_time: Mutex<()>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Save {
    pub commit: String,
    pub is_first: bool,
    pub left_out: Vec<LeftOut>,
}

#[derive(Debug)]
pub enum CantSave {
    HoldsTooMuch,
    Failed(GitError),
}

impl Copies {
    pub fn new(
        git: &Git,
        home: &Path,
        session: &SessionId,
        folder: &Path,
        folder_hash: &str,
    ) -> Copies {
        let session_folder = home.join(SESSIONS).join(&session.0);
        let path = session_folder.join(COPIES).join(folder_hash);
        Copies {
            folder: folder.to_path_buf(),
            store: Store::new(git, path, folder),
            limits: Limits::default(),
            one_save_at_a_time: Mutex::default(),
        }
    }

    pub fn with_limits(mut self, limits: Limits) -> Copies {
        self.limits = limits;
        self
    }

    pub fn git(&self) -> &Git {
        self.store.git()
    }

    pub fn save(&self) -> Result<Save, CantSave> {
        let _held = self
            .one_save_at_a_time
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        match self.try_to_save() {
            Err(CantSave::Failed(GitError::Failed { .. })) if self.store.is_broken() => {
                tracing::warn!(folder = %self.folder.display(), "tako's copies of a folder are broken, so they start again");
                self.store.remove()?;
                self.try_to_save()
            }
            saved => saved,
        }
    }

    fn try_to_save(&self) -> Result<Save, CantSave> {
        let mut listing = Listing::of(&self.folder, self.limits)?;
        self.store.make_if_missing()?;
        self.store.unlock()?;
        index::update(self.git(), &self.folder, &mut listing)?;
        let last = self.store.last_save()?;
        let commit = self.store.commit_index(last.as_deref())?;
        Ok(Save {
            commit,
            is_first: last.is_none(),
            left_out: listing.left_out,
        })
    }
}

impl From<GitError> for CantSave {
    fn from(error: GitError) -> CantSave {
        CantSave::Failed(error)
    }
}

impl From<io::Error> for CantSave {
    fn from(error: io::Error) -> CantSave {
        CantSave::Failed(GitError::Files(error))
    }
}

#[cfg(test)]
mod tests;
