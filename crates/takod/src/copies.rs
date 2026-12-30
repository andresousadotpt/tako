mod at_save;
mod index;
pub mod listing;
mod look;
mod of_sessions;
mod record;
pub mod scope;
mod store;
pub mod tree;
pub mod undo;
pub mod yours;

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError, TryLockError};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use tako_protocol::types::SessionId;

use self::at_save::Seen;
use self::listing::Listing;
pub use self::listing::{LeftOut, Limits, WhyLeftOut, is_never_looked_in};
pub use self::look::Look;
pub use self::of_sessions::SessionCopies;
use self::scope::Scope;
use self::store::Store;
use crate::git::{Git, GitError};
use crate::sessions::SESSIONS;

const COPIES: &str = "copies";
const TURN_POLL: Duration = Duration::from_millis(10);

#[derive(Debug)]
pub struct Copies {
    folder: PathBuf,
    store: Store,
    limits: Limits,
    is_over: Mutex<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Save {
    pub commit: String,
    pub is_first: bool,
    pub left_out: Vec<LeftOut>,
    seen: Seen,
}

#[derive(Debug)]
pub enum CantSave {
    HoldsTooMuch,
    Failed(GitError),
}

pub fn store_of(home: &Path, session: &SessionId, folder_hash: &str) -> PathBuf {
    let session_folder = home.join(SESSIONS).join(&session.0);
    session_folder.join(COPIES).join(folder_hash)
}

impl Copies {
    pub fn new(
        git: &Git,
        home: &Path,
        session: &SessionId,
        folder: &Path,
        folder_hash: &str,
    ) -> Copies {
        Copies {
            folder: folder.to_path_buf(),
            store: Store::new(git, store_of(home, session, folder_hash), folder),
            limits: Limits::default(),
            is_over: Mutex::default(),
        }
    }

    pub fn with_limits(mut self, limits: Limits) -> Copies {
        self.limits = limits;
        self
    }

    pub fn git(&self) -> &Git {
        self.store.git()
    }

    pub fn with_own_objects(&self, own: &Path) -> Git {
        let objects = self.store.objects();
        self.git().clone().with_objects(own, &objects)
    }

    pub fn tree_now(&self, git: &Git) -> Result<String, CantSave> {
        let is_over = self.one_at_a_time_until(git.deadline())?;
        if *is_over {
            return Err(CantSave::from(io::Error::from(io::ErrorKind::NotFound)));
        }
        let limits = Limits {
            deadline: git.deadline(),
            ..self.limits
        };
        let mut listing = Listing::of(&self.folder, limits, &Scope::Everything)?;
        self.store.make_if_missing()?;
        let place = tempfile::tempdir()?;
        let own_index = place.path().join("index");
        self.store.copy_index_to(&own_index)?;
        let git = git.clone().with_index(&own_index);
        index::update(&git, &self.folder, &mut listing)?;
        Ok(git.read_line(&self.folder, &["write-tree"])?)
    }

    pub fn save(&self) -> Result<Save, CantSave> {
        let is_over = self.one_at_a_time();
        self.save_now(&is_over)
    }

    fn save_now(&self, is_over: &MutexGuard<'_, bool>) -> Result<Save, CantSave> {
        if **is_over {
            return Err(CantSave::from(io::Error::from(io::ErrorKind::NotFound)));
        }
        match self.try_to_save() {
            Err(CantSave::Failed(GitError::Failed { .. })) if self.store.is_broken() => {
                self.start_again()
            }
            saved => saved,
        }
    }

    pub fn keep_as_the_base(&self, save: &Save) {
        self.keep_the_folder(save, &self.store.at_the_base());
    }

    fn keep_the_folder(&self, save: &Save, place: &Path) {
        let at_save = save.seen.clone().at_save(&self.folder, &save.commit);
        if let Err(error) = at_save.and_then(|at_save| at_save.write(place)) {
            tracing::warn!(%error, folder = %self.folder.display(), "can't keep what a folder held at a save");
        }
    }

    pub fn look(&self, base: &str, scope: &Scope) -> Result<Look, CantSave> {
        look::since(&self.store, &self.folder, self.limits, base, scope)
    }

    pub fn save_if_lost(&self, base: &str) -> Result<Option<Save>, CantSave> {
        let is_over = self.one_at_a_time();
        if *is_over {
            return Ok(None);
        }
        if self.store.is_broken() {
            return self.start_again().map(Some);
        }
        if self.store.has(base) {
            return Ok(None);
        }
        let save = self.try_to_save()?;
        self.keep_as_the_base(&save);
        Ok(Some(save))
    }

    fn start_again(&self) -> Result<Save, CantSave> {
        tracing::warn!(folder = %self.folder.display(), "tako's copies of a folder are broken, so they start again");
        self.store.remove()?;
        self.try_to_save()
    }

    pub fn end(&self) {
        *self.one_at_a_time() = true;
    }

    fn one_at_a_time(&self) -> MutexGuard<'_, bool> {
        self.is_over.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn one_at_a_time_until(
        &self,
        deadline: Option<Instant>,
    ) -> Result<MutexGuard<'_, bool>, CantSave> {
        let Some(deadline) = deadline else {
            return Ok(self.one_at_a_time());
        };
        loop {
            match self.is_over.try_lock() {
                Ok(is_over) => return Ok(is_over),
                Err(TryLockError::Poisoned(poisoned)) => return Ok(poisoned.into_inner()),
                Err(TryLockError::WouldBlock) if Instant::now() < deadline => {
                    thread::sleep(TURN_POLL);
                }
                Err(TryLockError::WouldBlock) => {
                    return Err(CantSave::from(io::Error::from(io::ErrorKind::TimedOut)));
                }
            }
        }
    }

    fn try_to_save(&self) -> Result<Save, CantSave> {
        let at = SystemTime::now();
        let mut listing = Listing::of(&self.folder, self.limits, &Scope::Everything)?;
        self.store.make_if_missing()?;
        self.store.unlock()?;
        index::update(self.git(), &self.folder, &mut listing)?;
        let last = self.store.last_save()?;
        let commit = self.store.commit_index(last.as_deref())?;
        let save = Save {
            commit,
            is_first: last.is_none(),
            seen: Seen::of(at, &listing),
            left_out: listing.left_out,
        };
        if save.is_first {
            self.keep_as_the_base(&save);
        }
        Ok(save)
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
