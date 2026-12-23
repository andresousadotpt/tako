use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use tokio::time::{Instant, sleep};

use super::walk::{Paths, walk};

const FRESH_FOR: Duration = Duration::from_secs(10);
const KEPT_FOR: Duration = Duration::from_secs(5 * 60);

#[derive(Debug, Default, Clone)]
pub struct FileLists {
    kept: Arc<Mutex<HashMap<PathBuf, Kept>>>,
}

#[derive(Debug)]
struct Kept {
    list: Arc<FileList>,
    used_at: Instant,
}

impl FileLists {
    pub async fn paths(&self, folder: &Path) -> io::Result<Paths> {
        self.list_of(folder).paths(folder).await
    }

    fn list_of(&self, folder: &Path) -> Arc<FileList> {
        let mut kept = self.kept();
        if let Some(found) = kept.get_mut(folder) {
            found.used_at = Instant::now();
            return Arc::clone(&found.list);
        }
        let list = Arc::new(FileList::default());
        let new = Kept {
            list: Arc::clone(&list),
            used_at: Instant::now(),
        };
        kept.insert(folder.to_path_buf(), new);
        tokio::spawn(self.clone().drop_when_unused(folder.to_path_buf()));
        list
    }

    async fn drop_when_unused(self, folder: PathBuf) {
        while let Some(left) = self.drop_or_time_left(&folder) {
            sleep(left).await;
        }
    }

    fn drop_or_time_left(&self, folder: &Path) -> Option<Duration> {
        let mut kept = self.kept();
        let unused_for = kept.get(folder)?.used_at.elapsed();
        if unused_for >= KEPT_FOR {
            kept.remove(folder);
            return None;
        }
        Some(KEPT_FOR - unused_for)
    }

    fn kept(&self) -> MutexGuard<'_, HashMap<PathBuf, Kept>> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[derive(Debug, Default)]
struct FileList {
    walked: tokio::sync::Mutex<Option<Walked>>,
}

#[derive(Debug)]
struct Walked {
    paths: Paths,
    at: Instant,
    walks_again: bool,
}

impl Walked {
    fn now(paths: Paths) -> Walked {
        Walked {
            paths,
            at: Instant::now(),
            walks_again: false,
        }
    }
}

impl FileList {
    async fn paths(self: Arc<Self>, folder: &Path) -> io::Result<Paths> {
        let mut walked = self.walked.lock().await;
        if let Some(old) = walked.as_mut() {
            if old.at.elapsed() > FRESH_FOR && !old.walks_again {
                old.walks_again = true;
                tokio::spawn(Arc::clone(&self).walk_again(folder.to_path_buf()));
            }
            return Ok(Arc::clone(&old.paths));
        }
        let paths = walk(folder.to_path_buf()).await?;
        *walked = Some(Walked::now(Arc::clone(&paths)));
        Ok(paths)
    }

    async fn walk_again(self: Arc<Self>, folder: PathBuf) {
        let paths = walk(folder).await;
        *self.walked.lock().await = paths.ok().map(Walked::now);
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use tokio::time::advance;

    use super::*;

    async fn count(lists: &FileLists, folder: &Path) -> usize {
        lists.paths(folder).await.unwrap().len()
    }

    fn one_file() -> tempfile::TempDir {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join("a.ts"), "").unwrap();
        folder
    }

    async fn wait_for_the_walk(lists: &FileLists, folder: &Path) {
        let list = lists.list_of(folder);
        loop {
            let walks = list.walked.lock().await;
            if walks.as_ref().is_none_or(|walked| !walked.walks_again) {
                return;
            }
            drop(walks);
            tokio::task::yield_now().await;
        }
    }

    #[tokio::test(start_paused = true)]
    async fn an_old_list_answers_while_a_new_walk_runs() {
        let folder = one_file();
        let lists = FileLists::default();
        assert_eq!(count(&lists, folder.path()).await, 1);
        fs::write(folder.path().join("b.ts"), "").unwrap();
        advance(FRESH_FOR).await;
        assert_eq!(count(&lists, folder.path()).await, 1);
        advance(Duration::from_secs(1)).await;
        assert_eq!(count(&lists, folder.path()).await, 1);
        wait_for_the_walk(&lists, folder.path()).await;
        assert_eq!(count(&lists, folder.path()).await, 2);
    }

    #[tokio::test(start_paused = true)]
    async fn a_folder_that_went_away_fails_after_the_next_walk() {
        let folder = one_file();
        let path = folder.path().to_path_buf();
        let lists = FileLists::default();
        assert_eq!(count(&lists, &path).await, 1);
        drop(folder);
        advance(FRESH_FOR * 2).await;
        assert_eq!(count(&lists, &path).await, 1);
        wait_for_the_walk(&lists, &path).await;
        assert!(lists.paths(&path).await.is_err());
    }

    #[tokio::test(start_paused = true)]
    async fn a_list_goes_five_minutes_after_its_last_use() {
        let folder = one_file();
        let lists = FileLists::default();
        count(&lists, folder.path()).await;
        sleep(KEPT_FOR / 2).await;
        count(&lists, folder.path()).await;
        sleep(KEPT_FOR * 3 / 4).await;
        assert_eq!(lists.kept().len(), 1);
        sleep(KEPT_FOR / 2).await;
        assert!(lists.kept().is_empty());
    }
}
