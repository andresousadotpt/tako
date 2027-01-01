use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use notify_debouncer_full::notify::{self, Event, RecommendedWatcher, RecursiveMode, Watcher};
use notify_debouncer_full::{Config, DebounceEventResult, Debouncer, NoCache, new_debouncer_opt};
use tako_protocol::syntax_themes;
use tokio::sync::mpsc::UnboundedSender;

use crate::agents::adapter::ADAPTERS_FOLDER;
use crate::agents::download::INSTALLED_AGENTS;
use crate::agents::load::agents_folder;
use crate::agents::node::NODE_FOLDER;
use crate::definitions::arm::ARMS;
use crate::definitions::loop_file::LOOPS;
use crate::definitions::schedule::SCHEDULES;
use crate::language_servers::CARGO_FOLDERS;
use crate::layout;
use crate::learner::LEARNER_FOLDER;
use crate::practice::try_it::TRIES;
use crate::practice::{PRACTICE, REVIEWS_FILE};
use crate::schedules::log::SCHEDULE_RUNS;
use crate::scratch::SCRATCH;
use crate::sessions::SESSIONS;
use crate::trust::record::REPOS_FOLDER;
use crate::worktrees::WORKTREES;

pub const DEBOUNCE: Duration = Duration::from_millis(250);
pub const SKIPPED: [&str; 9] = [
    SESSIONS,
    ADAPTERS_FOLDER,
    INSTALLED_AGENTS,
    NODE_FOLDER,
    WORKTREES,
    SCRATCH,
    CARGO_FOLDERS,
    TRIES,
    SCHEDULE_RUNS,
];

pub type HomeWatcher = RecommendedWatcher;
pub type CodeWatcher = Debouncer<RecommendedWatcher, NoCache>;

pub fn watch_code(
    handler: impl FnMut(DebounceEventResult) + Send + 'static,
) -> notify::Result<CodeWatcher> {
    let config = Config::default()
        .with_timeout(DEBOUNCE)
        .with_notify_config(notify::Config::default().with_follow_symlinks(false));
    new_debouncer_opt(config, handler, NoCache)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Paths(Vec<PathBuf>),
    Rescan,
}

pub struct HomeChanged {
    pub settings: UnboundedSender<()>,
    pub agents: UnboundedSender<()>,
    pub arms: UnboundedSender<()>,
    pub loops: UnboundedSender<()>,
    pub mcp: UnboundedSender<()>,
    pub syntax_themes: UnboundedSender<()>,
    pub repos: UnboundedSender<()>,
    pub learner: UnboundedSender<()>,
    pub practice: UnboundedSender<()>,
    pub schedules: UnboundedSender<()>,
}

pub fn watch_home(
    home: &Path,
    changed: HomeChanged,
    files_changed: impl Fn(Change) + Send + 'static,
) -> notify::Result<HomeWatcher> {
    let home = fs::canonicalize(home)?;
    let settings = layout::settings_path(&home);
    let agents = agents_folder(&home);
    let arms = home.join(ARMS.folder);
    let loops = home.join(LOOPS.folder);
    let schedules = home.join(SCHEDULES.folder);
    let mcp = home.join(layout::MCP_FILE);
    let syntax_themes = syntax_themes::folder(&home);
    let repos = home.join(REPOS_FOLDER);
    let learner = home.join(LEARNER_FOLDER);
    let skipped: Vec<PathBuf> = SKIPPED.iter().map(|folder| home.join(folder)).collect();
    let route = move |change: Change| {
        let change = without_skipped(change, &skipped);
        if change == Change::Paths(Vec::new()) {
            return;
        }
        if touches_file(&change, &settings) {
            let _ = changed.settings.send(());
        }
        if touches_folder(&change, &agents) {
            let _ = changed.agents.send(());
        }
        if touches_folder(&change, &arms) {
            let _ = changed.arms.send(());
        }
        if touches_folder(&change, &loops) {
            let _ = changed.loops.send(());
        }
        if touches_folder(&change, &schedules) {
            let _ = changed.schedules.send(());
        }
        if touches_file(&change, &mcp) {
            let _ = changed.mcp.send(());
        }
        if touches_folder(&change, &syntax_themes) {
            let _ = changed.syntax_themes.send(());
        }
        if touches_folder(&change, &repos) {
            let _ = changed.repos.send(());
        }
        if touches_folder(&change, &learner) || touches_folder(&change, &repos) {
            let _ = changed.learner.send(());
        }
        if touches_practice(&change) {
            let _ = changed.practice.send(());
        }
        files_changed(change);
    };
    let (heard, events) = mpsc::channel();
    let mut watcher = notify::recommended_watcher(heard)?;
    watcher.watch(&home, RecursiveMode::Recursive)?;
    thread::Builder::new()
        .name("home-watcher".into())
        .spawn(move || {
            while let Some(change) = next_change(&events) {
                route(change);
            }
        })
        .map_err(notify::Error::io)?;
    Ok(watcher)
}

fn next_change(events: &Receiver<notify::Result<Event>>) -> Option<Change> {
    let mut heard = vec![events.recv().ok()?];
    let until = Instant::now() + DEBOUNCE;
    while let Some(left) = until.checked_duration_since(Instant::now())
        && let Ok(event) = events.recv_timeout(left)
    {
        heard.push(event);
    }
    Some(change_of(heard))
}

fn change_of(heard: Vec<notify::Result<Event>>) -> Change {
    let mut paths = BTreeSet::new();
    for event in heard {
        match event {
            Ok(event) if !event.need_rescan() => paths.extend(event.paths),
            _ => return Change::Rescan,
        }
    }
    Change::Paths(paths.into_iter().collect())
}

fn without_skipped(change: Change, skipped: &[PathBuf]) -> Change {
    match change {
        Change::Rescan => Change::Rescan,
        Change::Paths(paths) => Change::Paths(
            paths
                .into_iter()
                .filter(|path| !skipped.iter().any(|folder| path.starts_with(folder)))
                .collect(),
        ),
    }
}

fn touches_file(change: &Change, file: &PathBuf) -> bool {
    match change {
        Change::Rescan => true,
        Change::Paths(paths) => paths.contains(file),
    }
}

fn touches_practice(change: &Change) -> bool {
    let is_practice =
        |path: &PathBuf| path.ends_with(REVIEWS_FILE) || path.iter().any(|part| part == PRACTICE);
    match change {
        Change::Rescan => true,
        Change::Paths(paths) => paths.iter().any(is_practice),
    }
}

fn touches_folder(change: &Change, folder: &Path) -> bool {
    match change {
        Change::Rescan => true,
        Change::Paths(paths) => paths.iter().any(|path| path.starts_with(folder)),
    }
}

#[cfg(test)]
mod tests {
    use notify::event::{CreateKind, Flag, ModifyKind, RenameMode};
    use notify_debouncer_full::notify::EventKind;

    use super::*;

    #[test]
    fn drops_paths_in_folders_that_arms_and_tools_fill() {
        let home = Path::new("/home/.tako");
        let skipped: Vec<PathBuf> = SKIPPED.iter().map(|folder| home.join(folder)).collect();
        let note = home.join("notes/idea.md");
        let change = Change::Paths(vec![
            home.join("worktrees/local/abc/api/fake-1/src/lib.rs"),
            home.join("adapters/codex-acp@2.16.1/package.json"),
            home.join("cargo/local/abc/registry/src/lib.rs"),
            home.join("sessions/api.yaml"),
            home.join("scratch/session/notes.txt"),
            home.join("tries/x1/copy/practice/net.ts"),
            home.join("schedule-runs/backup/runs.jsonl"),
            note.clone(),
        ]);
        assert_eq!(without_skipped(change, &skipped), Change::Paths(vec![note]));
    }

    #[test]
    fn keeps_both_names_of_a_file_that_moves_right_after_you_made_it() {
        let created = || Event::new(EventKind::Create(CreateKind::File));
        let moved = || Event::new(EventKind::Modify(ModifyKind::Name(RenameMode::Any)));
        let (heard, events) = mpsc::channel();
        for event in [
            created().add_path("notes/old.md".into()),
            created().add_path("notes/old.md".into()),
            moved().add_path("notes/old.md".into()),
            moved().add_path("notes/new.md".into()),
        ] {
            heard.send(Ok(event)).unwrap();
        }
        assert_eq!(
            next_change(&events),
            Some(Change::Paths(vec![
                "notes/new.md".into(),
                "notes/old.md".into()
            ]))
        );
        drop(heard);
        assert_eq!(next_change(&events), None);
    }

    #[test]
    fn rescans_after_a_missed_event() {
        let one = || Ok(Event::new(EventKind::Any).add_path("notes/a.md".into()));
        let missed = Event::new(EventKind::Other).set_flag(Flag::Rescan);
        assert_eq!(change_of(vec![one(), Ok(missed)]), Change::Rescan);
        assert_eq!(
            change_of(vec![one(), Err(notify::Error::generic("gone"))]),
            Change::Rescan
        );
    }

    #[test]
    fn keeps_a_rescan() {
        assert_eq!(without_skipped(Change::Rescan, &[]), Change::Rescan);
    }
}
