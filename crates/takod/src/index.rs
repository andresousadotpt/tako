pub mod best_line;
mod cache;
mod chunks;
mod code;
mod database;
mod docs;
mod folders;
mod indexer;
mod live;
mod notes;
mod report;
pub mod search;
mod store;
mod tokenizer;
pub(crate) mod walk;
mod worker;

pub use docs::KNOWLEDGE_FILE;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock};
use std::thread::{self, JoinHandle};

use notify_debouncer_full::notify::{RecursiveMode, Watcher};
use tako_protocol::bot::BotId;
use tako_protocol::index::{
    CodeSearchParams, CodeSearchResult, DocHit, DocKind, DocsSearchParams, DocsSearchResult,
    IndexProgress, IndexStatusResult, RootStatus,
};
use tako_protocol::learner::Area;
use tako_protocol::note::{Note, NoteListFiltersResult, NoteListParams, NoteListResult};
use tako_protocol::storage::RepoId;

use crate::learner::concepts::Concepts;
use crate::watcher::HomeWatcher;

pub use cache::{DATABASE_FILE, create_private_folder, mac_cache_folder, xdg_cache_folder};
pub use chunks::{Chunk, ChunkId, MARKDOWN, MAX_CODE_FILE_BYTES, cut};
pub use database::{OpenError, open_reader, open_writer};
pub use folders::{Move, move_repo_data};
pub use live::Live;
pub use search::ArmDoc;
pub use store::{StoreError, repo_key};

pub const KNOWLEDGE_LIBRARY_KEY: &str = "knowledge_library";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Job {
    Changed(Vec<PathBuf>),
    Rescan,
    LookForFolders,
    Library(Vec<PathBuf>),
    Folder { path: PathBuf, repo: RepoId },
    Rebuild,
}

pub fn doc_kind(relative: &std::path::Path) -> Option<DocKind> {
    docs::place(relative).map(|place| place.kind)
}

pub type Progress = Box<dyn Fn(IndexProgress) + Send>;
pub type NotesChanged = Box<dyn Fn() + Send>;

#[derive(Default)]
pub struct Shared {
    live: RwLock<Option<Live>>,
    jobs: Mutex<Option<std::sync::mpsc::Sender<Job>>>,
    roots: Mutex<Vec<RootStatus>>,
    rebuilding: AtomicBool,
    watcher: Mutex<Option<HomeWatcher>>,
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Shared {
    fn send(&self, job: Job) {
        if let Some(jobs) = locked(&self.jobs).as_ref() {
            let _ = jobs.send(job);
        }
    }

    fn watch(&self, path: &std::path::Path) {
        if let Some(watcher) = locked(&self.watcher).as_mut()
            && let Err(error) = watcher.watch(path, RecursiveMode::Recursive)
        {
            tracing::warn!(path = %path.display(), %error, "can't watch the folder");
        }
    }

    fn unwatch(&self, path: &std::path::Path) {
        if let Some(watcher) = locked(&self.watcher).as_mut() {
            let _ = watcher.unwatch(path);
        }
    }
}

#[derive(Default, Clone)]
pub struct Index {
    shared: Arc<Shared>,
}

pub struct IndexSetup {
    pub home: PathBuf,
    pub cache: PathBuf,
    pub git: PathBuf,
    pub progress: Progress,
    pub notes_changed: NotesChanged,
}

pub struct Running {
    shared: Arc<Shared>,
    stopping: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Index {
    pub fn start(&self, setup: IndexSetup) -> Running {
        let (jobs, received) = std::sync::mpsc::channel();
        *locked(&self.shared.jobs) = Some(jobs);
        let stopping = Arc::new(AtomicBool::new(false));
        let worker = worker::Worker::new(setup, Arc::clone(&self.shared), Arc::clone(&stopping));
        let thread = thread::Builder::new()
            .name("takod-index".to_string())
            .spawn(move || worker.run(&received))
            .inspect_err(|error| tracing::error!(%error, "can't start the indexer"))
            .ok();
        Running {
            shared: Arc::clone(&self.shared),
            stopping,
            thread,
        }
    }

    pub fn send(&self, job: Job) {
        self.shared.send(job);
    }

    pub fn rebuild(&self) {
        self.shared.rebuilding.store(true, Ordering::Relaxed);
        self.send(Job::Rebuild);
    }

    pub fn search_docs(&self, params: &DocsSearchParams) -> Result<DocsSearchResult, StoreError> {
        self.read(|live| live.search_docs(params))
    }

    pub fn search_docs_for_an_arm(
        &self,
        params: &DocsSearchParams,
        repos: &[RepoId],
    ) -> Result<Vec<ArmDoc>, StoreError> {
        self.read(|live| live.search_docs_for_an_arm(params, repos))
    }

    pub fn search_docs_of_a_bot(
        &self,
        params: &DocsSearchParams,
        bot: &BotId,
    ) -> Result<Vec<DocHit>, StoreError> {
        self.read(|live| live.search_docs_of_a_bot(params, bot))
    }

    pub fn search_code(&self, params: &CodeSearchParams) -> Result<CodeSearchResult, StoreError> {
        self.read(|live| live.search_code(params))
    }

    pub fn list_notes(
        &self,
        params: &NoteListParams,
        concepts: &Concepts,
    ) -> Result<NoteListResult, StoreError> {
        self.read(|live| live.with_reader(|reader| notes::list::list(reader, params, concepts)))
    }

    pub fn get_note(&self, path_in_home: &str) -> Result<Option<Note>, StoreError> {
        self.read(|live| live.with_reader(|reader| notes::list::get(reader, path_in_home)))
    }

    pub fn list_note_filters(
        &self,
        concepts: &Concepts,
    ) -> Result<NoteListFiltersResult, StoreError> {
        self.read(|live| live.with_reader(|reader| notes::filters::list(reader, concepts)))
    }

    pub fn areas_with_your_notes(&self, concepts: &Concepts) -> Result<Vec<Area>, StoreError> {
        self.read(|live| {
            live.with_reader(|reader| notes::filters::areas_with_your_notes(reader, concepts))
        })
    }

    fn read<T: Default>(
        &self,
        read: impl FnOnce(&Live) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        let live = self
            .shared
            .live
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        live.as_ref().map_or_else(|| Ok(T::default()), read)
    }

    pub fn status(&self) -> IndexStatusResult {
        IndexStatusResult {
            rebuilding: self.shared.rebuilding.load(Ordering::Relaxed),
            roots: locked(&self.shared.roots).clone(),
        }
    }
}

impl Running {
    pub fn keep_watcher(&self, watcher: HomeWatcher) {
        *locked(&self.shared.watcher) = Some(watcher);
    }

    pub fn jobs(&self) -> Option<std::sync::mpsc::Sender<Job>> {
        locked(&self.shared.jobs).clone()
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stopping.store(true, Ordering::Relaxed);
        drop(locked(&self.shared.watcher).take());
        drop(locked(&self.shared.jobs).take());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
