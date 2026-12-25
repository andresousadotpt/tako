use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use ignore::WalkBuilder;
use lsp_types::FileChangeType;
use notify_debouncer_full::notify::event::ModifyKind;
use notify_debouncer_full::notify::{self, EventKind, RecursiveMode};
use notify_debouncer_full::{DebounceEventResult, DebouncedEvent};
use tako_protocol::language_server::Language;
use tokio::sync::mpsc::UnboundedSender;

use super::cargo_fetch::changes_libraries;
use super::program_files::{CARGO_FOLDER, Found};
use super::reach::{Reach, Watched};
use crate::watcher::{CodeWatcher, watch_code};

const MOST_NEW_FILES: usize = 10_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    ProgramFiles,
    Libraries(BTreeSet<PathBuf>),
    Files(Vec<(PathBuf, FileChangeType)>),
    Unknown,
}

#[derive(Debug, Default)]
struct LastScan {
    found: Option<Found>,
    changed_since: Option<Vec<PathBuf>>,
}

impl LastScan {
    fn note(&mut self, paths: &BTreeSet<PathBuf>) -> bool {
        if let Some(changed) = &mut self.changed_since {
            changed.extend(paths.iter().cloned());
            return false;
        }
        self.found
            .as_ref()
            .is_some_and(|found| paths.iter().any(|path| found.is_touched_by(path)))
    }

    fn finish(&mut self, found: Found) -> bool {
        let changed = self.changed_since.take().unwrap_or_default();
        let is_old = changed.iter().any(|path| found.is_touched_by(path));
        self.found = Some(found);
        is_old
    }
}

pub struct FolderWatch {
    reach: Reach,
    last_scan: Arc<Mutex<LastScan>>,
    changed: UnboundedSender<Change>,
    _watcher: CodeWatcher,
}

impl FolderWatch {
    pub fn start(
        language: Language,
        reach: Reach,
        changed: UnboundedSender<Change>,
    ) -> notify::Result<FolderWatch> {
        let last_scan: Arc<Mutex<LastScan>> = Arc::default();
        let (scan, tells) = (Arc::clone(&last_scan), changed.clone());
        let mut watcher = watch_code(move |events| {
            if let Some(change) = change_of(language, &scan, &events) {
                let _ = tells.send(change);
            }
        })?;
        let Watched {
            every_folder_in,
            single_folders,
            above_the_top_folder,
        } = reach.watched();
        if let Some(folder) = &every_folder_in {
            watcher.watch(folder, RecursiveMode::Recursive)?;
        }
        if language == Language::Rust || every_folder_in.is_none() {
            watch_each(&mut watcher, &single_folders)?;
        }
        if language == Language::Rust {
            for place in &above_the_top_folder {
                watcher.watch(place, RecursiveMode::NonRecursive)?;
            }
        }
        Ok(FolderWatch {
            reach,
            last_scan,
            changed,
            _watcher: watcher,
        })
    }

    pub fn is_for(&self, reach: &Reach) -> bool {
        self.reach.top_folder == reach.top_folder && self.reach.watched() == reach.watched()
    }

    pub fn covers(&self, file: &Path) -> bool {
        self.reach.covers(file)
    }

    pub fn scan(&self) -> io::Result<Found> {
        locked(&self.last_scan).changed_since = Some(Vec::new());
        let scanned = self.reach.scan();
        let mut last_scan = locked(&self.last_scan);
        let found = scanned.inspect_err(|_| last_scan.changed_since = None)?;
        if last_scan.finish(found.clone()) {
            let _ = self.changed.send(Change::ProgramFiles);
        }
        Ok(found)
    }
}

fn watch_each(watcher: &mut CodeWatcher, folders: &[PathBuf]) -> notify::Result<()> {
    for folder in folders {
        watcher.watch(folder, RecursiveMode::NonRecursive)?;
        let cargo = folder.join(CARGO_FOLDER);
        if cargo.is_dir() {
            watcher.watch(&cargo, RecursiveMode::NonRecursive)?;
        }
    }
    Ok(())
}

fn change_of(
    language: Language,
    last_scan: &Mutex<LastScan>,
    events: &DebounceEventResult,
) -> Option<Change> {
    let events = match events {
        Ok(events) if !events.iter().any(|event| event.need_rescan()) => events,
        _ => return Some(Change::Unknown),
    };
    let events: Vec<&DebouncedEvent> = events
        .iter()
        .filter(|event| !matches!(event.kind, EventKind::Access(_)))
        .collect();
    match language {
        Language::Rust => {
            let paths: BTreeSet<PathBuf> = events
                .iter()
                .flat_map(|event| event.paths.iter().cloned())
                .collect();
            if locked(last_scan).note(&paths) {
                return Some(Change::ProgramFiles);
            }
            let libraries: BTreeSet<PathBuf> = paths
                .into_iter()
                .filter(|path| changes_libraries(path))
                .collect();
            (!libraries.is_empty()).then_some(Change::Libraries(libraries))
        }
        Language::Typescript => {
            let files: Vec<_> = events.into_iter().flat_map(file_changes).collect();
            (!files.is_empty()).then_some(Change::Files(files))
        }
    }
}

fn file_changes(event: &DebouncedEvent) -> Vec<(PathBuf, FileChangeType)> {
    let may_be_new = matches!(
        event.kind,
        EventKind::Create(_) | EventKind::Modify(ModifyKind::Name(_))
    );
    event
        .paths
        .iter()
        .flat_map(|path| {
            if !path.exists() {
                vec![(path.clone(), FileChangeType::DELETED)]
            } else if !may_be_new {
                vec![(path.clone(), FileChangeType::CHANGED)]
            } else {
                new_files(path)
            }
        })
        .collect()
}

fn new_files(path: &Path) -> Vec<(PathBuf, FileChangeType)> {
    WalkBuilder::new(path)
        .standard_filters(false)
        .follow_links(false)
        .build()
        .flatten()
        .take(MOST_NEW_FILES)
        .filter(|entry| entry.file_type().is_some_and(|kind| !kind.is_dir()))
        .map(|entry| (entry.into_path(), FileChangeType::CREATED))
        .collect()
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::time::Instant;

    use notify_debouncer_full::notify::Event;
    use notify_debouncer_full::notify::event::{CreateKind, DataChange, Flag};

    use super::*;
    use crate::language_servers::program_files::scan;

    const TOOLCHAIN: &str = "rust-toolchain";

    struct Setup {
        _folder: tempfile::TempDir,
        root: PathBuf,
        last_scan: Mutex<LastScan>,
    }

    fn setup() -> Setup {
        let folder = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(folder.path()).unwrap();
        fs::write(root.join("a.ts"), "").unwrap();
        Setup {
            _folder: folder,
            root,
            last_scan: Mutex::default(),
        }
    }

    impl Setup {
        fn events(&self, kind: EventKind, paths: &[&str]) -> DebounceEventResult {
            let events = paths.iter().map(|path| DebouncedEvent {
                event: Event::new(kind).add_path(self.root.join(path)),
                time: Instant::now(),
            });
            Ok(events.collect())
        }

        fn found(&self) -> Found {
            scan(&self.root, &self.root, &[]).unwrap()
        }

        fn change(&self, language: Language, kind: EventKind, path: &str) -> Option<Change> {
            change_of(language, &self.last_scan, &self.events(kind, &[path]))
        }
    }

    const EDIT: EventKind = EventKind::Modify(ModifyKind::Data(DataChange::Any));
    const NEW: EventKind = EventKind::Create(CreateKind::Any);

    #[test]
    fn only_a_program_file_or_a_new_library_tells_the_server_for_rust() {
        let setup = setup();
        locked(&setup.last_scan).finish(setup.found());
        let change = |path| setup.change(Language::Rust, EDIT, path);
        assert_eq!(change(TOOLCHAIN), Some(Change::ProgramFiles));
        assert_eq!(change("a.rs"), None);
        let manifest = BTreeSet::from([setup.root.join("api/Cargo.toml")]);
        assert_eq!(change("api/Cargo.toml"), Some(Change::Libraries(manifest)));
    }

    #[test]
    fn a_change_during_a_scan_counts_when_the_scan_ends() {
        let setup = setup();
        locked(&setup.last_scan).changed_since = Some(Vec::new());
        assert_eq!(setup.change(Language::Rust, EDIT, TOOLCHAIN), None);
        assert!(locked(&setup.last_scan).finish(setup.found()));
        assert!(!locked(&setup.last_scan).finish(setup.found()));
    }

    #[test]
    fn tsc_hears_about_new_changed_and_deleted_files() {
        let setup = setup();
        let change = |kind, path: &str| match setup.change(Language::Typescript, kind, path) {
            Some(Change::Files(files)) => files.into_iter().map(|(_, kind)| kind).collect(),
            _ => Vec::new(),
        };
        assert_eq!(change(EDIT, "a.ts"), [FileChangeType::CHANGED]);
        assert_eq!(change(NEW, "a.ts"), [FileChangeType::CREATED]);
        assert_eq!(change(EDIT, "gone.ts"), [FileChangeType::DELETED]);
    }

    #[test]
    fn a_new_folder_brings_its_files() {
        let setup = setup();
        fs::create_dir_all(setup.root.join("lib/deep")).unwrap();
        fs::write(setup.root.join("lib/deep/b.ts"), "").unwrap();
        let expected = (setup.root.join("lib/deep/b.ts"), FileChangeType::CREATED);
        assert_eq!(
            setup.change(Language::Typescript, NEW, "lib"),
            Some(Change::Files(vec![expected]))
        );
    }

    #[test]
    fn lost_events_are_an_unknown_change() {
        let setup = setup();
        let mut events = setup.events(EDIT, &["a.ts"]).unwrap();
        events[0].event = events[0].event.clone().set_flag(Flag::Rescan);
        for language in [Language::Rust, Language::Typescript] {
            assert_eq!(
                change_of(language, &setup.last_scan, &Ok(events.clone())),
                Some(Change::Unknown)
            );
        }
    }
}
