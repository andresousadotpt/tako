use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use notify_debouncer_full::notify::{RecommendedWatcher, RecursiveMode};
use notify_debouncer_full::{DebounceEventResult, Debouncer, RecommendedCache, new_debouncer};
use tokio::sync::mpsc::UnboundedSender;

use crate::agents::load::agents_folder;
use crate::layout;

pub const DEBOUNCE: Duration = Duration::from_millis(250);

pub type HomeWatcher = Debouncer<RecommendedWatcher, RecommendedCache>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Paths(Vec<PathBuf>),
    Rescan,
}

pub struct HomeChanged {
    pub settings: UnboundedSender<()>,
    pub agents: UnboundedSender<()>,
}

pub fn watch_home(
    home: &Path,
    changed: HomeChanged,
    files_changed: impl Fn(Change) + Send + 'static,
) -> notify_debouncer_full::notify::Result<HomeWatcher> {
    let home = fs::canonicalize(home)?;
    let settings = layout::settings_path(&home);
    let agents = agents_folder(&home);
    let mut watcher = new_debouncer(DEBOUNCE, None, move |result: DebounceEventResult| {
        let change = change_of(&result);
        if touches_settings(&change, &settings) {
            let _ = changed.settings.send(());
        }
        if touches_folder(&change, &agents) {
            let _ = changed.agents.send(());
        }
        files_changed(change);
    })?;
    watcher.watch(&home, RecursiveMode::Recursive)?;
    Ok(watcher)
}

fn change_of(result: &DebounceEventResult) -> Change {
    match result {
        Err(_) => Change::Rescan,
        Ok(events) if events.iter().any(|event| event.need_rescan()) => Change::Rescan,
        Ok(events) => Change::Paths(
            events
                .iter()
                .flat_map(|event| event.paths.iter().cloned())
                .collect(),
        ),
    }
}

fn touches_settings(change: &Change, settings: &PathBuf) -> bool {
    match change {
        Change::Rescan => true,
        Change::Paths(paths) => paths.contains(settings),
    }
}

fn touches_folder(change: &Change, folder: &Path) -> bool {
    match change {
        Change::Rescan => true,
        Change::Paths(paths) => paths.iter().any(|path| path.starts_with(folder)),
    }
}
