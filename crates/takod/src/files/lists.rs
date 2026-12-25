use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use tako_protocol::file::MAX_FILES_PER_FOLDER;
use tokio::time::{Instant, sleep};

use super::walk::{FolderFiles, walk};
use crate::index::walk::IgnoreRules;

const FRESH_FOR: Duration = Duration::from_secs(10);
const KEPT_FOR: Duration = Duration::from_secs(5 * 60);

#[derive(Debug, Clone)]
pub struct FileLists {
    home: PathBuf,
    max_files: usize,
    kept: Arc<Mutex<HashMap<PathBuf, Kept>>>,
}

impl Default for FileLists {
    fn default() -> FileLists {
        FileLists::with_at_most(MAX_FILES_PER_FOLDER)
    }
}

#[derive(Debug)]
struct Kept {
    list: Arc<FileList>,
    used_at: Instant,
}

impl FileLists {
    pub fn with_at_most(max_files: usize) -> FileLists {
        FileLists {
            home: PathBuf::new(),
            max_files,
            kept: Arc::default(),
        }
    }

    pub fn in_home(home: &Path) -> FileLists {
        FileLists {
            home: home.to_path_buf(),
            ..FileLists::default()
        }
    }

    pub async fn files(&self, folder: &Path) -> io::Result<FolderFiles> {
        self.list_of(folder).files(folder).await
    }

    pub fn forget(&self, folder: &Path) {
        self.kept().remove(folder);
    }

    fn list_of(&self, folder: &Path) -> Arc<FileList> {
        let mut kept = self.kept();
        if let Some(found) = kept.get_mut(folder) {
            found.used_at = Instant::now();
            return Arc::clone(&found.list);
        }
        let list = Arc::new(FileList {
            rules: IgnoreRules::of(&self.home, folder),
            max_files: self.max_files,
            walked: tokio::sync::Mutex::default(),
        });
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

#[derive(Debug)]
struct FileList {
    rules: IgnoreRules,
    max_files: usize,
    walked: tokio::sync::Mutex<Option<Walked>>,
}

#[derive(Debug)]
struct Walked {
    files: FolderFiles,
    at: Instant,
    walks_again: bool,
}

impl Walked {
    fn now(files: FolderFiles) -> Walked {
        Walked {
            files,
            at: Instant::now(),
            walks_again: false,
        }
    }
}

impl FileList {
    async fn files(self: Arc<Self>, folder: &Path) -> io::Result<FolderFiles> {
        let mut walked = self.walked.lock().await;
        if let Some(old) = walked.as_mut() {
            if old.at.elapsed() > FRESH_FOR && !old.walks_again {
                old.walks_again = true;
                tokio::spawn(Arc::clone(&self).walk_again(folder.to_path_buf()));
            }
            return Ok(old.files.clone());
        }
        let files = walk(folder.to_path_buf(), self.rules, self.max_files).await?;
        *walked = Some(Walked::now(files.clone()));
        Ok(files)
    }

    async fn walk_again(self: Arc<Self>, folder: PathBuf) {
        let files = walk(folder, self.rules, self.max_files).await;
        *self.walked.lock().await = files.ok().map(Walked::now);
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use tokio::time::advance;

    use super::*;

    async fn count(lists: &FileLists, folder: &Path) -> usize {
        lists.files(folder).await.unwrap().paths.len()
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
        assert!(lists.files(&path).await.is_err());
    }

    #[tokio::test(start_paused = true)]
    async fn a_forgotten_folder_is_walked_again() {
        let folder = one_file();
        let lists = FileLists::default();
        assert_eq!(count(&lists, folder.path()).await, 1);
        fs::write(folder.path().join("b.ts"), "").unwrap();
        lists.forget(folder.path());
        assert_eq!(count(&lists, folder.path()).await, 2);
    }

    #[tokio::test(start_paused = true)]
    async fn a_new_walk_stops_at_the_limit_too() {
        let folder = one_file();
        let lists = FileLists::with_at_most(1);
        assert!(!lists.files(folder.path()).await.unwrap().is_cut_short);
        fs::write(folder.path().join("b.ts"), "").unwrap();
        advance(FRESH_FOR * 2).await;
        count(&lists, folder.path()).await;
        wait_for_the_walk(&lists, folder.path()).await;
        let files = lists.files(folder.path()).await.unwrap();
        assert_eq!((files.paths.len(), files.is_cut_short), (1, true));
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
