use std::collections::{BTreeSet, HashSet};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, PoisonError};
use std::time::Duration;

use tako_protocol::index::{RootKind, root_of};
use tako_protocol::storage::RepoId;

use crate::index::cache::CacheFolder;
use crate::index::docs;
use crate::index::folders::{self, Move};
use crate::index::indexer;
use crate::index::live::Live;
use crate::index::report::Reporter;
use crate::index::store::{Committed, Root, Store, StoreError, StoreResult};
use crate::index::walk;
use crate::index::{IndexSetup, Job, Shared};
use crate::repo_id;

const STOP_CHECK: Duration = Duration::from_millis(100);
const COMMIT_EVERY: usize = 200;

#[derive(Default)]
struct Batch {
    changed: BTreeSet<PathBuf>,
    rescan: bool,
    library: Option<Vec<PathBuf>>,
    folders: Vec<(PathBuf, RepoId)>,
    rebuild: bool,
}

impl Batch {
    fn add(&mut self, job: Job) {
        match job {
            Job::Changed(paths) => self.changed.extend(paths),
            Job::Rescan => self.rescan = true,
            Job::LookForFolders => {}
            Job::Library(paths) => self.library = Some(paths),
            Job::Folder { path, repo } => self.folders.push((path, repo)),
            Job::Rebuild => self.rebuild = true,
        }
    }
}

pub struct Worker {
    home: PathBuf,
    cache: CacheFolder,
    git: PathBuf,
    reporter: Reporter,
    stopping: Arc<AtomicBool>,
    store: Option<Store>,
    library: Vec<PathBuf>,
    walked: HashSet<PathBuf>,
    gone: HashSet<PathBuf>,
}

impl Worker {
    pub fn new(setup: IndexSetup, shared: Arc<Shared>, stopping: Arc<AtomicBool>) -> Worker {
        Worker {
            home: std::fs::canonicalize(&setup.home).unwrap_or(setup.home),
            cache: CacheFolder::new(setup.cache),
            git: setup.git,
            reporter: Reporter::new(shared, setup.progress, setup.notes_changed),
            stopping,
            store: None,
            library: Vec::new(),
            walked: HashSet::new(),
            gone: HashSet::new(),
        }
    }

    pub fn run(mut self, jobs: &Receiver<Job>) {
        self.open_live();
        self.walk_tako();
        while let Some(batch) = self.next_batch(jobs) {
            self.run_batch(batch);
        }
        self.close_live();
    }

    fn is_stopping(&self) -> bool {
        self.stopping.load(Ordering::Relaxed)
    }

    fn next_batch(&mut self, jobs: &Receiver<Job>) -> Option<Batch> {
        let first = self.wait_for_job(jobs)?;
        let mut batch = Batch::default();
        batch.add(first);
        for job in jobs.try_iter() {
            batch.add(job);
        }
        Some(batch)
    }

    fn wait_for_job(&mut self, jobs: &Receiver<Job>) -> Option<Job> {
        if let Ok(job) = jobs.try_recv() {
            return Some(job);
        }
        self.close_code_writer();
        loop {
            if self.is_stopping() {
                return None;
            }
            match jobs.recv_timeout(STOP_CHECK) {
                Ok(job) => return Some(job),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return None,
            }
        }
    }

    fn run_batch(&mut self, batch: Batch) {
        if let Some(library) = batch.library {
            self.sync_library(library);
        }
        for (folder, repo) in batch.folders {
            self.record_folder(&folder, &repo);
        }
        self.look_for_the_folders();
        if batch.rescan {
            self.walked.clear();
            self.walk_tako();
            self.walk_library();
        } else if !batch.changed.is_empty() {
            self.index_paths(&batch.changed);
        }
        if batch.rebuild {
            self.rebuild();
        }
    }

    fn open_live(&mut self) {
        match self.open_store() {
            Ok(store) => self.publish(store),
            Err(error) => self.stop_tako_root(&error),
        }
    }

    fn open_store(&self) -> StoreResult<Store> {
        if let Err(error) = self.cache.remove_leftovers() {
            tracing::warn!(%error, "can't clean up the index cache");
        }
        if !self.cache.has_current_format() {
            self.reset_cache();
        }
        Store::open(self.cache.clone()).or_else(|error| {
            tracing::warn!(%error, "rebuilding the index cache");
            self.reset_cache();
            Store::open(self.cache.clone())
        })
    }

    fn reset_cache(&self) {
        let reset = self.cache.clear().and_then(|()| self.cache.create());
        if let Err(error) = reset {
            tracing::error!(%error, "can't reset the index cache");
        }
    }

    fn publish(&mut self, store: Store) {
        let live = Live::open(store.cache.database(), store.code_index());
        match live {
            Ok(live) => {
                *self.live_slot() = Some(live);
                self.store = Some(store);
            }
            Err(error) => self.stop_tako_root(&error),
        }
    }

    fn live_slot(&self) -> std::sync::RwLockWriteGuard<'_, Option<Live>> {
        self.reporter
            .shared()
            .live
            .write()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn stop_tako_root(&self, error: &StoreError) {
        tracing::error!(%error, "indexing stopped");
        self.reporter
            .stopped(&self.home, RootKind::Tako, &error.to_string());
    }

    fn close_live(&mut self) {
        *self.live_slot() = None;
        if let Some(store) = self.store.take()
            && let Err(error) = store.close()
        {
            tracing::warn!(%error, "can't close the index");
        }
    }

    fn close_code_writer(&mut self) {
        if let Some(store) = self.store.as_mut()
            && let Err(error) = store.close_code_writer()
        {
            tracing::warn!(%error, "can't close the code index writer");
        }
    }

    fn commit_live(&mut self) {
        let Some(store) = self.store.as_mut() else {
            return;
        };
        match store.commit() {
            Ok(committed) => show(committed, &self.reporter),
            Err(error) => tracing::error!(%error, "can't save the index"),
        }
    }

    fn reload_code(&self) {
        reload_code(&self.reporter);
    }

    fn walk_tako(&mut self) {
        let Some(store) = self.store.as_mut() else {
            return;
        };
        let walked = store
            .add_root(&self.home, RootKind::Tako, None)
            .and_then(|root| walk_root(store, &root, &self.reporter, &self.stopping, true));
        if let Err(error) = walked {
            self.stop_tako_root(&error);
        }
        self.reload_code();
    }

    fn walk_library(&mut self) {
        for path in self.library.clone() {
            self.walk_library_root(&path);
        }
    }

    fn look_for_the_folders(&mut self) {
        for path in self.library.clone() {
            let is_gone = readable_folder(&path).is_err();
            if is_gone != self.gone.contains(&path) {
                self.walked.remove(&path);
                self.walk_library_root(&path);
            }
        }
    }

    fn walk_library_root(&mut self, path: &Path) {
        if self.walked.contains(path) {
            return;
        }
        let Some(store) = self.store.as_mut() else {
            return;
        };
        if let Err(error) = readable_folder(path) {
            self.gone.insert(path.to_path_buf());
            self.reporter.stopped(path, RootKind::Library, &error);
            return;
        }
        self.gone.remove(path);
        let repo = repo_id::identify(&self.git, &self.home, path)
            .ok()
            .flatten();
        let walked = store
            .add_root(
                path,
                RootKind::Library,
                repo.as_ref().map(|repo| repo.0.as_str()),
            )
            .and_then(|root| walk_root(store, &root, &self.reporter, &self.stopping, true));
        match walked {
            Ok(()) => {
                self.walked.insert(path.to_path_buf());
                self.reporter.shared().watch(path);
            }
            Err(error) => self
                .reporter
                .stopped(path, RootKind::Library, &error.to_string()),
        }
        self.reload_code();
    }

    fn sync_library(&mut self, paths: Vec<PathBuf>) {
        self.library = paths.iter().map(|path| root_of(path)).collect();
        self.gone.clear();
        self.remove_unlinked_roots();
        self.commit_live();
        self.walk_library();
    }

    fn remove_unlinked_roots(&mut self) {
        let Some(store) = self.store.as_mut() else {
            return;
        };
        let roots = store.roots().unwrap_or_default();
        for root in roots {
            if root.kind != RootKind::Library || self.library.contains(&root.path) {
                continue;
            }
            self.reporter.shared().unwatch(&root.path);
            self.reporter.removed(&root.path);
            self.walked.remove(&root.path);
            if let Err(error) = store.remove_root(&root) {
                tracing::warn!(root = %root.path.display(), %error, "can't remove the root");
            }
        }
    }

    fn record_folder(&mut self, folder: &Path, repo: &RepoId) {
        let Some(store) = self.store.as_mut() else {
            return;
        };
        let folder = canonical(folder);
        let old = store.folder_repo(&folder).ok().flatten();
        if let Err(error) = store.save_folder(&folder, &repo.0) {
            tracing::warn!(folder = %folder.display(), %error, "can't save the folder");
        }
        self.commit_live();
        if let Some(old) = old.filter(|old| *old != repo.0) {
            self.move_repo_data(&old, &repo.0);
        }
    }

    fn move_repo_data(&self, old: &str, new: &str) {
        match folders::move_repo_data(&self.home, old, new) {
            Ok(Move::BothExist) => {
                tracing::warn!(old, new, "the repo ID changed, and both repos have data");
            }
            Ok(_) => {}
            Err(error) => tracing::error!(old, new, %error, "can't move the repo data"),
        }
    }

    fn index_paths(&mut self, paths: &BTreeSet<PathBuf>) {
        let Some(store) = self.store.as_mut() else {
            return;
        };
        let roots = store.roots().unwrap_or_default();
        let mut listed = walk::ListedPlaces::default();
        for path in paths {
            if let Some(root) = root_for(&roots, path)
                && !self.gone.contains(&root.path)
                && is_indexed_place(root, path, &mut listed)
                && let Err(error) = index_changed(store, root, path)
            {
                tracing::warn!(path = %path.display(), %error, "can't index the path");
            }
        }
        self.commit_live();
    }

    fn rebuild(&mut self) {
        match self.build_side_store() {
            Ok(Some(side)) => self.swap_in(side),
            Ok(None) => {}
            Err(error) => tracing::error!(%error, "the rebuild failed"),
        }
        let _ = self.cache.remove_leftovers();
        self.reporter
            .shared()
            .rebuilding
            .store(false, Ordering::Relaxed);
    }

    fn build_side_store(&mut self) -> StoreResult<Option<Store>> {
        self.commit_live();
        self.cache.remove_leftovers()?;
        let side_folder = self.cache.rebuild();
        side_folder.create()?;
        let mut side = Store::open(side_folder)?;
        if self.store.is_some() {
            side.copy_folders_from(&self.cache.database())?;
        }
        let tako = side.add_root(&self.home, RootKind::Tako, None)?;
        walk_root(&mut side, &tako, &self.reporter, &self.stopping, false)?;
        for path in self.library.clone() {
            if self.is_stopping() {
                return Ok(None);
            }
            if readable_folder(&path).is_ok() {
                let repo = repo_id::identify(&self.git, &self.home, &path)
                    .ok()
                    .flatten();
                let root = side.add_root(
                    &path,
                    RootKind::Library,
                    repo.as_ref().map(|repo| repo.0.as_str()),
                )?;
                walk_root(&mut side, &root, &self.reporter, &self.stopping, false)?;
            }
        }
        Ok((!self.is_stopping()).then_some(side))
    }

    fn swap_in(&mut self, side: Store) {
        let side_folder = side.cache.clone();
        if let Err(error) = side.close() {
            tracing::error!(%error, "can't finish the rebuild");
            return;
        }
        let shared = self.reporter.shared_arc();
        let mut live_slot = shared.live.write().unwrap_or_else(PoisonError::into_inner);
        *live_slot = None;
        if let Some(store) = self.store.take()
            && let Err(error) = store.close()
        {
            tracing::error!(%error, "can't close the old index");
        }
        if let Err(error) = self.cache.swap_in(&side_folder) {
            tracing::error!(%error, "can't swap in the rebuilt index");
        }
        let reopened = self.open_store().and_then(|store| {
            let live = Live::open(store.cache.database(), store.code_index())?;
            Ok((store, live))
        });
        match reopened {
            Ok((store, live)) => {
                *live_slot = Some(live);
                self.store = Some(store);
            }
            Err(error) => self.stop_tako_root(&error),
        }
        drop(live_slot);
        self.reporter.notes_changed();
    }
}

fn walk_root(
    store: &mut Store,
    root: &Root,
    reporter: &Reporter,
    stopping: &AtomicBool,
    is_live: bool,
) -> StoreResult<()> {
    let files = match root.kind {
        RootKind::Tako => walk::tako_files(&root.path),
        RootKind::Library => walk::library_files(&root.path),
    };
    let mut gone = store.file_paths(root)?;
    reporter.started(&root.path, root.kind, files.len() as u64);
    for (done, path) in files.iter().enumerate() {
        if stopping.load(Ordering::Relaxed) {
            return Ok(());
        }
        if let Some(relative) = indexer::relative_text(root, path) {
            gone.remove(&relative);
        }
        index_one(store, root, path)?;
        if (done + 1).is_multiple_of(COMMIT_EVERY) {
            commit(store, reporter, is_live)?;
        }
        reporter.advanced(&root.path, done as u64 + 1);
    }
    for relative in gone {
        store.remove_files(root, &relative)?;
    }
    store.set_root_state(root, "ready", None)?;
    commit(store, reporter, is_live)?;
    reporter.finished(&root.path);
    Ok(())
}

fn commit(store: &mut Store, reporter: &Reporter, is_live: bool) -> StoreResult<()> {
    let committed = store.commit()?;
    if is_live {
        show(committed, reporter);
    }
    Ok(())
}

fn show(committed: Committed, reporter: &Reporter) {
    if committed.code_changed {
        reload_code(reporter);
    }
    if committed.notes_changed {
        reporter.notes_changed();
    }
}

fn reload_code(reporter: &Reporter) {
    let live = reporter
        .shared()
        .live
        .read()
        .unwrap_or_else(PoisonError::into_inner);
    if let Some(live) = live.as_ref() {
        live.reload_code();
    }
}

fn index_one(store: &mut Store, root: &Root, path: &Path) -> StoreResult<()> {
    match indexer::index_path(store, root, path) {
        Ok(_) => Ok(()),
        Err(StoreError::Io(error)) => {
            tracing::warn!(path = %path.display(), %error, "can't read the file");
            Ok(())
        }
        Err(error) => Err(error),
    }
}

fn index_changed(store: &mut Store, root: &Root, path: &Path) -> StoreResult<()> {
    if path.is_dir() {
        for file in walk::library_files(path) {
            index_one(store, root, &file)?;
        }
        return Ok(());
    }
    index_one(store, root, path)
}

fn is_indexed_place(root: &Root, path: &Path, listed: &mut walk::ListedPlaces) -> bool {
    match root.kind {
        RootKind::Tako => path
            .strip_prefix(&root.path)
            .is_ok_and(docs::is_in_doc_folder),
        RootKind::Library => !path.exists() || path == root.path || listed.hold(&root.path, path),
    }
}

fn root_for<'a>(roots: &'a [Root], path: &Path) -> Option<&'a Root> {
    roots
        .iter()
        .filter(|root| path.starts_with(&root.path))
        .max_by_key(|root| root.path.as_os_str().len())
}

fn readable_folder(path: &Path) -> Result<(), String> {
    if !path.is_absolute() {
        return Err("Use an absolute path.".to_string());
    }
    std::fs::read_dir(path)
        .map(|_| ())
        .map_err(|error| match error.kind() {
            ErrorKind::NotFound => "The folder isn't there anymore.".to_string(),
            _ => format!("Can't read the folder: {error}"),
        })
}

fn canonical(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}
