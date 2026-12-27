use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use rusqlite::Connection;
use tako_protocol::index::RootState;
use tako_protocol::meaning::{Meaning, MeaningState};

use crate::index::Index;
use crate::meaning::download::{Download, DownloadError};
use crate::meaning::folders::Folders;
use crate::meaning::model::ModelError;
use crate::meaning::reading::{self, Counts};
use crate::meaning::vectors::Vectors;
use crate::meaning::{Nudge, Report, Shared, locked};

const AFTER_THE_LAST_CHANGE: Duration = Duration::from_secs(10);
const MODEL_QUITS_AFTER: Duration = Duration::from_secs(60);
const LOOK_WHILE_THE_MODEL_RUNS: Duration = Duration::from_secs(5);
const LOOK_FOR_POWER: Duration = Duration::from_secs(5);
const NOTHING_TO_DO: Duration = Duration::from_secs(3600);
const FIRST_GUESS_SECONDS: f64 = 0.6;
const WEIGHT_OF_THE_LAST: f64 = 0.1;
const MB: u64 = 1_000_000;

pub struct Worker {
    shared: Arc<Shared>,
    index: Index,
    report: Report,
    nudges: Receiver<Nudge>,
    vectors: Option<Vectors>,
    due: Option<Instant>,
    seconds_per_chunk: f64,
    is_first_look: bool,
}

enum Look {
    ReadNext(PathBuf),
    GetTheModel,
    Nothing,
}

impl Worker {
    pub fn new(
        shared: Arc<Shared>,
        index: Index,
        report: Report,
        nudges: Receiver<Nudge>,
    ) -> Worker {
        Worker {
            shared,
            index,
            report,
            nudges,
            vectors: None,
            due: None,
            seconds_per_chunk: FIRST_GUESS_SECONDS,
            is_first_look: true,
        }
    }

    pub fn run(mut self) {
        while !self.shared.is_stopping() {
            if self.due.is_some_and(|due| due <= Instant::now()) {
                self.due = None;
                self.catch_up();
            }
            self.shared.model.quit_after(MODEL_QUITS_AFTER);
            if !self.listen_for(self.patience()) {
                break;
            }
        }
        self.shared.model.quit();
    }

    fn patience(&self) -> Duration {
        let rest = if self.shared.model.is_running() {
            LOOK_WHILE_THE_MODEL_RUNS
        } else {
            NOTHING_TO_DO
        };
        match self.due {
            Some(due) => rest.min(due.saturating_duration_since(Instant::now())),
            None => rest,
        }
    }

    fn listen_for(&mut self, time: Duration) -> bool {
        match self.nudges.recv_timeout(time) {
            Ok(Nudge::Now) => self.due = Some(Instant::now()),
            Ok(Nudge::Soon) => self.due = Some(Instant::now() + AFTER_THE_LAST_CHANGE),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return false,
        }
        true
    }

    fn catch_up(&mut self) {
        let mut finished = HashSet::new();
        while !self.shared.is_stopping() {
            let Some(folders) = self.shared.folders() else {
                return;
            };
            if !self.open_vectors() {
                return;
            }
            match self.look(&folders, &finished) {
                Ok(Look::ReadNext(root)) => {
                    self.read(&root);
                    finished.insert(root);
                }
                Ok(Look::GetTheModel) => {
                    if !self.get_the_model() {
                        return;
                    }
                }
                Ok(Look::Nothing) => {
                    if folders.by_meaning().is_empty() {
                        self.remove_the_model();
                    }
                    self.forget_what_left(&folders);
                    self.is_first_look = false;
                    return;
                }
                Err(error) => {
                    tracing::warn!(%error, "can't read the index for search by meaning");
                    return;
                }
            }
        }
    }

    fn open_vectors(&mut self) -> bool {
        if self.vectors.is_none() || !self.shared.database.exists() {
            self.vectors = Vectors::open(&self.shared.database)
                .inspect_err(|error| tracing::error!(%error, "can't open the vectors"))
                .ok();
        }
        self.vectors.is_some()
    }

    fn database(&self) -> rusqlite::Result<Connection> {
        reading::open(&self.shared.index_database, &self.shared.database)
    }

    fn look(&self, folders: &Folders, finished: &HashSet<PathBuf>) -> rusqlite::Result<Look> {
        let db = self.database()?;
        let has_the_model = self.shared.has_the_model();
        let mut next = None;
        let mut needs_the_model = false;
        for root in folders.library() {
            let counts = reading::counts(&db, root)?;
            let is_new_try = locked(&self.shared.try_again).remove(root);
            let known = self.shared.status(root);
            let has_failed = matches!(known.state, MeaningState::Stopped | MeaningState::NoModel);
            if !folders.reads(root) {
                self.set(root, MeaningState::Off, counts, None);
            } else if has_failed && !is_new_try && !self.can_go_on(known.state, has_the_model) {
                continue;
            } else if !self.is_indexed(root) {
                self.set(root, MeaningState::Waiting, counts, None);
            } else if !has_the_model {
                needs_the_model = true;
                self.set(root, MeaningState::Waiting, counts, None);
            } else if counts.done == counts.total || finished.contains(root) {
                self.set(root, MeaningState::Ready, counts, None);
            } else {
                self.set(root, MeaningState::Waiting, counts, None);
                next = next.or_else(|| Some(root.clone()));
            }
        }
        Ok(match next {
            Some(root) => Look::ReadNext(root),
            None if needs_the_model => Look::GetTheModel,
            None => Look::Nothing,
        })
    }

    fn can_go_on(&self, state: MeaningState, has_the_model: bool) -> bool {
        state == MeaningState::NoModel && has_the_model
    }

    fn is_indexed(&self, root: &Path) -> bool {
        self.index
            .status()
            .roots
            .iter()
            .any(|status| status.root == root && status.state == RootState::Ready)
    }

    fn set(&self, root: &Path, state: MeaningState, counts: Counts, error: Option<String>) {
        let left = counts.total.saturating_sub(counts.done);
        let seconds = (left as f64 * self.seconds_per_chunk).ceil() as u64;
        self.tell(
            root,
            Meaning {
                state,
                done: counts.done,
                total: counts.total,
                seconds_left: Some(seconds),
                error,
            },
        );
    }

    fn tell(&self, root: &Path, status: Meaning) {
        if self.shared.set_status(root, status) {
            (self.report)(root);
        }
    }

    fn read(&mut self, root: &Path) {
        let read = self.database().and_then(|db| {
            let counts = reading::counts(&db, root)?;
            self.set(root, MeaningState::Reading, counts, None);
            let mut done = counts.done;
            for file in reading::unread_files(&db, root)? {
                for chunk in reading::unread_chunks(&db, root, &file)? {
                    if !self.wait_for_power(root) {
                        return Ok(());
                    }
                    let started = Instant::now();
                    let vector = match self.shared.model.document(chunk.text) {
                        Ok(vector) => vector,
                        Err(error) => {
                            let done = Counts { done, ..counts };
                            self.stop(root, done, &file, &error);
                            return Ok(());
                        }
                    };
                    if let Some(vectors) = &self.vectors {
                        vectors.save(&chunk.id, &vector)?;
                    }
                    self.learn_the_speed(started.elapsed());
                    done = counts.total.min(done + 1);
                    if self.shared.wants(root) {
                        let done = Counts { done, ..counts };
                        self.set(root, MeaningState::Reading, done, None);
                    }
                }
            }
            if self.shared.wants(root) {
                let all = Counts {
                    done: counts.total,
                    ..counts
                };
                self.set(root, MeaningState::Ready, all, None);
            }
            Ok(())
        });
        if let Err(error) = read {
            let counts = Counts::default();
            let reason = format!("tako can't save what it read: {error}");
            self.set(root, MeaningState::Stopped, counts, Some(reason));
        }
    }

    fn stop(&self, root: &Path, counts: Counts, file: &str, error: &ModelError) {
        if self.shared.is_stopping() {
            return;
        }
        tracing::warn!(root = %root.display(), file, %error, "search by meaning stopped");
        let reason = match error {
            ModelError::Quit => format!("The model stopped while it read {file}."),
            ModelError::CantStart(_) | ModelError::Refused(_) => format!("{error}."),
        };
        self.set(root, MeaningState::Stopped, counts, Some(reason));
    }

    fn wait_for_power(&mut self, root: &Path) -> bool {
        while self.shared.wants(root) {
            if !self.shared.power.is_low() {
                return true;
            }
            let mut status = self.shared.status(root);
            status.state = MeaningState::Paused;
            self.tell(root, status);
            self.shared.model.quit_after(MODEL_QUITS_AFTER);
            if !self.listen_for(LOOK_FOR_POWER) {
                return false;
            }
        }
        false
    }

    fn learn_the_speed(&mut self, last: Duration) {
        self.seconds_per_chunk = self.seconds_per_chunk * (1.0 - WEIGHT_OF_THE_LAST)
            + last.as_secs_f64() * WEIGHT_OF_THE_LAST;
    }

    fn get_the_model(&self) -> bool {
        let source = &self.shared.source;
        let total = source.bytes();
        let first = || {
            let folders = self.shared.folders()?;
            folders
                .by_meaning()
                .iter()
                .find(|root| self.shared.status(root).state != MeaningState::Stopped)
                .cloned()
        };
        let show = |done: u64| {
            if let Some(root) = first() {
                self.tell(
                    &root,
                    Meaning {
                        state: MeaningState::Download,
                        done: done / MB * MB,
                        total,
                        ..Meaning::default()
                    },
                );
            }
        };
        show(source.done_in(&self.shared.models));
        let downloaded = Download {
            source,
            folder: &self.shared.models,
            is_wanted: &|| !self.shared.is_stopping() && first().is_some(),
            progress: &show,
        }
        .run();
        match downloaded {
            Ok(()) => true,
            Err(DownloadError::Stopped) => !self.shared.is_stopping(),
            Err(error) => {
                tracing::warn!(%error, "can't get the model");
                self.say_no_model(&error.to_string());
                false
            }
        }
    }

    fn say_no_model(&self, reason: &str) {
        let folders = self.shared.folders();
        for root in folders.iter().flat_map(Folders::by_meaning) {
            let status = Meaning {
                state: MeaningState::NoModel,
                error: Some(reason.to_string()),
                ..Meaning::default()
            };
            self.tell(root, status);
        }
    }

    fn remove_the_model(&self) {
        self.shared.model.quit();
        let models = &self.shared.models;
        let removed = self.shared.source.remove_from(models).and_then(|()| {
            if self.is_first_look {
                self.shared.source.remove_parts_from(models)
            } else {
                Ok(())
            }
        });
        if let Err(error) = removed {
            tracing::warn!(%error, "can't remove the model files");
        }
    }

    fn forget_what_left(&self, folders: &Folders) {
        let status = self.index.status();
        let is_whole = !status.rebuilding
            && folders.library().iter().all(|folder| {
                status
                    .roots
                    .iter()
                    .any(|root| root.root == *folder && root.state != RootState::Indexing)
            });
        if let Some(vectors) = self.vectors.as_ref().filter(|_| is_whole)
            && let Err(error) = vectors.forget_what_left(&self.shared.index_database)
        {
            tracing::warn!(%error, "can't remove old vectors");
        }
    }
}
