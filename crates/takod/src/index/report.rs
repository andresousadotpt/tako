use std::path::Path;
use std::sync::Arc;

use tako_protocol::index::{IndexProgress, RootKind, RootState, RootStatus};
use tako_protocol::meaning::Meaning;

use crate::index::{NotesChanged, Progress, Shared, locked};

pub const PROGRESS_EVERY: u64 = 100;

pub struct Reporter {
    shared: Arc<Shared>,
    progress: Progress,
    notes_changed: NotesChanged,
}

impl Reporter {
    pub fn new(shared: Arc<Shared>, progress: Progress, notes_changed: NotesChanged) -> Reporter {
        Reporter {
            shared,
            progress,
            notes_changed,
        }
    }

    pub fn notes_changed(&self) {
        (self.notes_changed)();
    }

    pub fn shared(&self) -> &Shared {
        &self.shared
    }

    pub fn shared_arc(&self) -> Arc<Shared> {
        Arc::clone(&self.shared)
    }

    pub fn started(&self, root: &Path, kind: RootKind, total: u64) {
        self.set(RootStatus {
            root: root.to_path_buf(),
            kind,
            state: RootState::Indexing,
            files: 0,
            total,
            error: None,
            meaning: Meaning::default(),
        });
    }

    pub fn advanced(&self, root: &Path, files: u64) {
        let total = self.update(root, |status| status.files = files);
        if files.is_multiple_of(PROGRESS_EVERY) {
            self.send(root, files, total, RootState::Indexing);
        }
    }

    pub fn finished(&self, root: &Path) {
        let mut files = 0;
        let total = self.update(root, |status| {
            status.state = RootState::Ready;
            files = status.files;
        });
        self.send(root, files, total, RootState::Ready);
    }

    pub fn stopped(&self, root: &Path, kind: RootKind, error: &str) {
        self.set(RootStatus {
            root: root.to_path_buf(),
            kind,
            state: RootState::Stopped,
            files: 0,
            total: 0,
            error: Some(error.to_string()),
            meaning: Meaning::default(),
        });
        self.send(root, 0, 0, RootState::Stopped);
    }

    pub fn removed(&self, root: &Path) {
        locked(&self.shared.roots).retain(|status| status.root != root);
    }

    fn set(&self, status: RootStatus) {
        let mut roots = locked(&self.shared.roots);
        match roots.iter_mut().find(|known| known.root == status.root) {
            Some(known) => *known = status,
            None => roots.push(status),
        }
    }

    fn update(&self, root: &Path, change: impl FnOnce(&mut RootStatus)) -> u64 {
        let mut roots = locked(&self.shared.roots);
        match roots.iter_mut().find(|known| known.root == root) {
            Some(status) => {
                change(status);
                status.total
            }
            None => 0,
        }
    }

    fn send(&self, root: &Path, files: u64, total: u64, state: RootState) {
        (self.progress)(IndexProgress {
            root: root.to_path_buf(),
            files,
            total,
            state,
            meaning: Meaning::default(),
        });
    }
}
