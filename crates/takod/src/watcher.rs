use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use notify_debouncer_full::notify::{RecommendedWatcher, RecursiveMode};
use notify_debouncer_full::{DebounceEventResult, Debouncer, RecommendedCache, new_debouncer};
use tokio::sync::mpsc::UnboundedSender;

use crate::layout;

pub const DEBOUNCE: Duration = Duration::from_millis(250);

pub type HomeWatcher = Debouncer<RecommendedWatcher, RecommendedCache>;

pub fn watch_settings(
    home: &Path,
    settings_changed: UnboundedSender<()>,
) -> notify_debouncer_full::notify::Result<HomeWatcher> {
    let home = fs::canonicalize(home)?;
    let settings = layout::settings_path(&home);
    let mut watcher = new_debouncer(DEBOUNCE, None, move |result: DebounceEventResult| {
        if touches(&result, &settings) {
            let _ = settings_changed.send(());
        }
    })?;
    watcher.watch(&home, RecursiveMode::Recursive)?;
    Ok(watcher)
}

fn touches(result: &DebounceEventResult, settings: &PathBuf) -> bool {
    match result {
        Err(_) => true,
        Ok(events) => events
            .iter()
            .any(|event| event.need_rescan() || event.paths.contains(settings)),
    }
}
