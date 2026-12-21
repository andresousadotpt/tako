use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

#[derive(Debug, Default)]
pub struct RepoWrites {
    locks: Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>,
}

impl RepoWrites {
    pub fn one_at_a_time<T>(&self, repo: &Path, write: impl FnOnce() -> T) -> T {
        let lock = self.lock_of(repo);
        let _held = lock.lock().unwrap_or_else(PoisonError::into_inner);
        write()
    }

    fn lock_of(&self, repo: &Path) -> Arc<Mutex<()>> {
        let mut locks = self.locks.lock().unwrap_or_else(PoisonError::into_inner);
        Arc::clone(locks.entry(repo.to_path_buf()).or_default())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::thread;
    use std::time::Duration;

    use super::*;

    const REPO: &str = "/repos/api/.git";
    const SHORT: Duration = Duration::from_millis(100);
    const LONG: Duration = Duration::from_secs(60);

    #[test]
    fn a_second_write_to_a_repo_waits() {
        let writes = Arc::new(RepoWrites::default());
        let other = Arc::clone(&writes);
        let (started, starts) = mpsc::channel();
        writes.one_at_a_time(Path::new(REPO), || {
            thread::spawn(move || other.one_at_a_time(Path::new(REPO), || started.send(())));
            assert!(starts.recv_timeout(SHORT).is_err());
        });
        assert!(starts.recv_timeout(LONG).is_ok());
    }

    #[test]
    fn a_write_to_another_repo_doesnt_wait() {
        let writes = RepoWrites::default();
        let both = writes.one_at_a_time(Path::new("/repos/api/.git"), || {
            writes.one_at_a_time(Path::new("/repos/web/.git"), || true)
        });
        assert!(both);
    }
}
