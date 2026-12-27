mod download;
mod folders;
mod model;
mod nearest;
mod reading;
mod vectors;
mod worker;

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};

use tako_platform::power::PowerMode;
use tako_protocol::index::{CodeHit, CodeSearchParams};
use tako_protocol::meaning::{Meaning, MeaningState};

use crate::index::Index;

pub use download::{ModelFile, ModelSource};
use folders::Folders;
use model::Model;

pub const SEARCH_BY_MEANING_KEY: &str = "search_by_meaning";
pub const MODEL_PROGRAM: &str = "tako-model";
pub(crate) const DATABASE_FILE: &str = "meaning.db";
pub(crate) const MODELS_FOLDER: &str = "models";

pub type Report = Box<dyn Fn(&Path) + Send>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nudge {
    Now,
    Soon,
}

pub struct MeaningSetup {
    pub cache: PathBuf,
    pub program: PathBuf,
    pub source: ModelSource,
    pub power: Arc<dyn PowerMode>,
}

struct Shared {
    index_database: PathBuf,
    database: PathBuf,
    models: PathBuf,
    source: ModelSource,
    power: Arc<dyn PowerMode>,
    model: Model,
    folders: Mutex<Option<Folders>>,
    statuses: Mutex<HashMap<PathBuf, Meaning>>,
    try_again: Mutex<HashSet<PathBuf>>,
    nudges: Mutex<Option<Sender<Nudge>>>,
    stopping: Arc<AtomicBool>,
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Shared {
    fn is_stopping(&self) -> bool {
        self.stopping.load(Ordering::Relaxed)
    }

    fn folders(&self) -> Option<Folders> {
        locked(&self.folders).clone()
    }

    fn wants(&self, root: &Path) -> bool {
        !self.is_stopping()
            && locked(&self.folders)
                .as_ref()
                .is_some_and(|folders| folders.reads(root))
    }

    fn status(&self, root: &Path) -> Meaning {
        locked(&self.statuses)
            .get(root)
            .cloned()
            .unwrap_or_default()
    }

    fn set_status(&self, root: &Path, status: Meaning) -> bool {
        let mut statuses = locked(&self.statuses);
        if statuses.get(root) == Some(&status) {
            return false;
        }
        statuses.insert(root.to_path_buf(), status);
        true
    }

    fn roots_with_no_model(&self) -> Vec<PathBuf> {
        locked(&self.statuses)
            .iter()
            .filter(|(_, status)| status.state == MeaningState::NoModel)
            .map(|(root, _)| root.clone())
            .collect()
    }

    fn has_the_model(&self) -> bool {
        self.source.is_complete_in(&self.models)
    }
}

pub struct SearchByMeaning {
    shared: Arc<Shared>,
}

pub struct Running {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl SearchByMeaning {
    pub fn new(setup: MeaningSetup) -> SearchByMeaning {
        let models = setup.cache.join(MODELS_FOLDER);
        let stopping = Arc::new(AtomicBool::new(false));
        let files = setup.source.paths_in(&models);
        SearchByMeaning {
            shared: Arc::new(Shared {
                index_database: setup.cache.join(crate::index::DATABASE_FILE),
                database: setup.cache.join(DATABASE_FILE),
                source: setup.source,
                power: setup.power,
                model: Model::new(setup.program, files, Arc::clone(&stopping)),
                models,
                folders: Mutex::new(None),
                statuses: Mutex::default(),
                try_again: Mutex::default(),
                nudges: Mutex::default(),
                stopping,
            }),
        }
    }

    pub fn start(&self, index: Index, report: Report) -> Running {
        let (nudges, received) = mpsc::channel();
        *locked(&self.shared.nudges) = Some(nudges);
        let worker = worker::Worker::new(Arc::clone(&self.shared), index, report, received);
        let thread = thread::Builder::new()
            .name("takod-meaning".to_string())
            .spawn(move || worker.run())
            .inspect_err(|error| tracing::error!(%error, "can't start search by meaning"))
            .ok();
        Running {
            shared: Arc::clone(&self.shared),
            thread,
        }
    }

    pub fn nudge(&self, nudge: Nudge) {
        if let Some(nudges) = locked(&self.shared.nudges).as_ref() {
            let _ = nudges.send(nudge);
        }
    }

    pub fn use_folders(&self, library: &[PathBuf], by_meaning: &[PathBuf]) {
        let folders = Folders::new(library, by_meaning);
        for root in folders.library() {
            let mut status = self.shared.status(root);
            let is_off = status.state == MeaningState::Off;
            if folders.reads(root) == is_off {
                status.state = if is_off {
                    MeaningState::Waiting
                } else {
                    MeaningState::Off
                };
                status.error = None;
                self.shared.set_status(root, status);
            }
        }
        locked(&self.shared.statuses).retain(|root, _| folders.library().contains(root));
        *locked(&self.shared.folders) = Some(folders);
        self.nudge(Nudge::Now);
    }

    pub fn read_again(&self, root: &Path) {
        let root = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
        let mut again = HashSet::from([root.clone()]);
        if self.shared.status(&root).state == MeaningState::NoModel {
            again.extend(self.shared.roots_with_no_model());
        }
        locked(&self.shared.try_again).extend(again);
        self.nudge(Nudge::Now);
    }

    pub fn status(&self, root: &Path) -> Meaning {
        self.shared.status(root)
    }

    pub fn find(&self, params: &CodeSearchParams, known: &[CodeHit]) -> Vec<CodeHit> {
        let roots = match self.shared.folders() {
            Some(folders) if self.shared.has_the_model() => folders.by_meaning().to_vec(),
            _ => return Vec::new(),
        };
        if roots.is_empty() || !self.shared.database.exists() {
            return Vec::new();
        }
        let vector = match self.shared.model.query(&params.query) {
            Ok(vector) => vector,
            Err(error) => {
                tracing::warn!(%error, "can't search by meaning");
                return Vec::new();
            }
        };
        reading::open(&self.shared.index_database, &self.shared.database)
            .and_then(|db| nearest::find(&db, &vector, &roots, params, known))
            .unwrap_or_else(|error| {
                tracing::warn!(%error, "can't read the vectors");
                Vec::new()
            })
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.shared.stopping.store(true, Ordering::Relaxed);
        drop(locked(&self.shared.nudges).take());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
