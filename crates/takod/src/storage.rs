use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::index::{IndexProgress, RootState};
use tako_protocol::method;
use tako_protocol::storage::{
    FileVaultCheckResult, KeyPath, RepoIdentifyResult, SettingsChanged, SettingsGetResult,
    SettingsSetParams,
};
use tako_protocol::syntax_themes;
use tako_protocol::types::Empty;
use tokio::sync::{mpsc, watch};

use crate::agent_methods;
use crate::arm_file_methods;
use crate::bots;
use crate::config::Config;
use crate::daemon::Daemon;
use crate::error::without_code;
use crate::filevault;
use crate::index::{self, Index, IndexSetup, Job, KNOWLEDGE_LIBRARY_KEY};
use crate::layout;
use crate::learner;
use crate::loop_methods;
use crate::mcp;
use crate::meaning::{self, MeaningSetup, Nudge, SEARCH_BY_MEANING_KEY, SearchByMeaning};
use crate::params::field;
use crate::practice_methods;
use crate::repo_id;
use crate::rules::load::PERMISSIONS_KEY;
use crate::schedules;
use crate::settings::{self, Reload, SetError, SettingsStore};
use crate::watcher::{self, Change, HomeChanged, HomeWatcher};

pub struct Storage {
    settings: Mutex<SettingsStore>,
    index: Index,
    meaning: SearchByMeaning,
    filevault: watch::Sender<Option<FileVaultCheckResult>>,
}

impl Storage {
    pub fn new(config: &Config) -> Storage {
        Storage {
            settings: Mutex::new(SettingsStore::new(layout::settings_path(&config.home))),
            index: Index::default(),
            meaning: SearchByMeaning::new(MeaningSetup {
                cache: config.cache.clone(),
                program: config.model_program.clone(),
                source: config.model_source.clone(),
                power: Arc::clone(&config.power),
            }),
            filevault: watch::Sender::new(None),
        }
    }

    pub fn index(&self) -> &Index {
        &self.index
    }

    pub fn meaning(&self) -> &SearchByMeaning {
        &self.meaning
    }

    fn settings(&self) -> MutexGuard<'_, SettingsStore> {
        self.settings.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub struct Running {
    _meaning: meaning::Running,
    _index: index::Running,
}

pub fn start(daemon: &Arc<Daemon>, is_new_home: bool) -> Running {
    start_filevault_check(daemon, is_new_home);
    read_the_usage_log(daemon);
    read_what_you_learned(daemon);
    let running = start_index(daemon);
    let meaning = start_meaning(daemon);
    if let Some(watcher) = start_watcher(daemon, &running) {
        running.keep_watcher(watcher);
    }
    daemon.reload_settings();
    daemon.link_knowledge_library();
    Running {
        _meaning: meaning,
        _index: running,
    }
}

fn read_the_usage_log(daemon: &Arc<Daemon>) {
    let daemon = Arc::clone(daemon);
    tokio::task::spawn_blocking(move || daemon.usage().read_the_log());
}

fn read_what_you_learned(daemon: &Arc<Daemon>) {
    let daemon = Arc::clone(daemon);
    tokio::task::spawn_blocking(move || daemon.learner().read_the_logs());
}

fn start_filevault_check(daemon: &Arc<Daemon>, is_new_home: bool) {
    let daemon = Arc::clone(daemon);
    tokio::task::spawn_blocking(move || {
        let state = daemon.config().disk_encryption.filevault();
        let result = filevault::check_result(state, is_new_home);
        if result.warn {
            tracing::warn!("FileVault is off. Your notes and bot memory are stored unencrypted.");
        }
        daemon.storage().filevault.send_replace(Some(result));
    });
}

fn start_index(daemon: &Arc<Daemon>) -> index::Running {
    let config = daemon.config();
    let weak = Arc::downgrade(daemon);
    let notes_changed = {
        let weak = Weak::clone(&weak);
        move || {
            if let Some(daemon) = weak.upgrade() {
                daemon.notify_apps(method::NOTE_CHANGED, Empty {});
            }
        }
    };
    daemon.storage().index.start(IndexSetup {
        home: config.home.clone(),
        cache: config.cache.clone(),
        git: config.git.clone(),
        progress: Box::new(move |progress| {
            if let Some(daemon) = weak.upgrade() {
                if progress.state == RootState::Ready {
                    daemon.storage().meaning.nudge(Nudge::Now);
                }
                let meaning = daemon.storage().meaning.status(&progress.root);
                let progress = IndexProgress {
                    meaning,
                    ..progress
                };
                daemon.notify_apps(method::INDEX_PROGRESS, progress);
            }
        }),
        notes_changed: Box::new(notes_changed),
    })
}

fn start_meaning(daemon: &Arc<Daemon>) -> meaning::Running {
    let weak = Arc::downgrade(daemon);
    let index = daemon.storage().index.clone();
    let report = move |root: &Path| {
        if let Some(daemon) = weak.upgrade() {
            daemon.report_meaning(root);
        }
    };
    daemon.storage().meaning.start(index, Box::new(report))
}

fn start_watcher(daemon: &Arc<Daemon>, running: &index::Running) -> Option<HomeWatcher> {
    let (settings_changed, mut changes) = mpsc::unbounded_channel();
    let (agents_changed, agent_changes) = mpsc::unbounded_channel();
    let (arms_changed, arm_changes) = mpsc::unbounded_channel();
    let (loops_changed, loop_changes) = mpsc::unbounded_channel();
    let (mcp_changed, mcp_changes) = mpsc::unbounded_channel();
    let (themes_changed, theme_changes) = mpsc::unbounded_channel();
    let (repos_changed, repo_changes) = mpsc::unbounded_channel();
    let (learner_changed, learner_changes) = mpsc::unbounded_channel();
    let (practice_changed, practice_changes) = mpsc::unbounded_channel();
    let (schedules_changed, schedule_changes) = mpsc::unbounded_channel();
    let jobs = running.jobs()?;
    let weak = Arc::downgrade(daemon);
    let files_changed = move |change| {
        let _ = jobs.send(match change {
            Change::Paths(paths) => Job::Changed(paths),
            Change::Rescan => Job::Rescan,
        });
        if let Some(daemon) = weak.upgrade() {
            daemon.storage().meaning.nudge(Nudge::Soon);
        }
    };
    let changed = HomeChanged {
        settings: settings_changed,
        agents: agents_changed,
        arms: arms_changed,
        loops: loops_changed,
        mcp: mcp_changed,
        syntax_themes: themes_changed,
        repos: repos_changed,
        learner: learner_changed,
        practice: practice_changed,
        schedules: schedules_changed,
    };
    let watcher = watcher::watch_home(&daemon.config().home, changed, files_changed)
        .inspect_err(|error| tracing::error!(%error, "can't watch the tako home"))
        .ok()?;
    reload_agents_on_change(daemon, agent_changes);
    notify_on_change(daemon, arm_changes, arm_file_methods::notify_changed);
    notify_on_change(daemon, loop_changes, loop_methods::notify_changed);
    notify_mcp_on_change(daemon, mcp_changes);
    notify_theme_on_change(daemon, theme_changes);
    look_at_repo_settings_on_change(daemon, repo_changes);
    notify_on_change(daemon, learner_changes, learner::files_changed);
    notify_on_change(daemon, practice_changes, practice_methods::notify_changed);
    notify_on_change(daemon, schedule_changes, schedules::changed);
    let daemon = Arc::clone(daemon);
    tokio::spawn(async move {
        while changes.recv().await.is_some() {
            daemon.reload_settings();
        }
    });
    Some(watcher)
}

fn reload_agents_on_change(daemon: &Arc<Daemon>, mut changes: mpsc::UnboundedReceiver<()>) {
    let daemon = Arc::clone(daemon);
    tokio::spawn(async move {
        while changes.recv().await.is_some() {
            agent_methods::reload(&daemon);
        }
    });
}

fn notify_on_change(
    daemon: &Arc<Daemon>,
    mut changes: mpsc::UnboundedReceiver<()>,
    notify: fn(&Daemon),
) {
    let daemon = Arc::clone(daemon);
    tokio::spawn(async move {
        while changes.recv().await.is_some() {
            notify(&daemon);
        }
    });
}

fn notify_mcp_on_change(daemon: &Arc<Daemon>, mut changes: mpsc::UnboundedReceiver<()>) {
    let daemon = Arc::clone(daemon);
    tokio::spawn(async move {
        while changes.recv().await.is_some() {
            mcp::yours::notify_changed(&daemon).await;
        }
    });
}

fn notify_theme_on_change(daemon: &Arc<Daemon>, mut changes: mpsc::UnboundedReceiver<()>) {
    let daemon = Arc::clone(daemon);
    tokio::spawn(async move {
        while changes.recv().await.is_some() {
            daemon.notify_settings_changed(vec![vec![syntax_themes::SETTING.to_string()]]);
        }
    });
}

fn look_at_repo_settings_on_change(daemon: &Arc<Daemon>, mut changes: mpsc::UnboundedReceiver<()>) {
    let daemon = Arc::clone(daemon);
    tokio::spawn(async move {
        while changes.recv().await.is_some() {
            daemon.language_servers().check_all();
            arm_file_methods::notify_changed(&daemon);
            schedules::changed(&daemon);
            bots::changed(&daemon);
        }
    });
}

impl Daemon {
    pub fn reload_settings(&self) {
        let reload = self.storage().settings().reload();
        if let Some(keys) = self.announce(reload) {
            self.notify_settings_changed(keys);
        }
    }

    pub fn settings(&self) -> SettingsGetResult {
        self.storage().settings().snapshot()
    }

    pub fn set_setting(&self, params: Option<&Value>) -> Result<Empty, RpcError> {
        let change = SettingsSetParams {
            key: field(params, "key")?,
            value: field(params, "value")?,
            shown: field(params, "shown")?,
        };
        if change.key.is_empty() {
            return Err(RpcError::invalid_params("key"));
        }
        self.write_setting(change.key.clone(), |_| change)?;
        Ok(Empty {})
    }

    pub fn change_setting(
        &self,
        key: KeyPath,
        change: impl FnOnce(&Value) -> Value,
    ) -> Result<(), RpcError> {
        self.write_setting(key.clone(), |now| SettingsSetParams {
            value: change(&now),
            shown: now,
            key,
        })
    }

    fn write_setting(
        &self,
        key: KeyPath,
        change: impl FnOnce(Value) -> SettingsSetParams,
    ) -> Result<(), RpcError> {
        let mut store = self.storage().settings();
        let reload = store.reload();
        let now = settings::file_value(&store.snapshot().values, &key);
        let written = store.write(&change(now));
        drop(store);
        let reloaded_keys = self.announce(reload).unwrap_or_default();
        let written_keys = written.map_err(|error| set_error(key, error))?;
        self.notify_settings_changed(settings::merge_keys(reloaded_keys, written_keys));
        Ok(())
    }

    fn announce(&self, reload: Reload) -> Option<Vec<KeyPath>> {
        match reload {
            Reload::Unchanged => None,
            Reload::Changed(keys) => Some(keys),
            Reload::Failed(error) => {
                self.notify_apps(method::FILE_FAILED, error);
                None
            }
        }
    }

    fn notify_settings_changed(&self, keys: Vec<KeyPath>) {
        if touches_top_key(&keys, KNOWLEDGE_LIBRARY_KEY)
            || touches_top_key(&keys, SEARCH_BY_MEANING_KEY)
        {
            self.link_knowledge_library();
        }
        if touches_top_key(&keys, PERMISSIONS_KEY) {
            self.arms().recheck_permissions();
        }
        self.notify_apps(method::SETTINGS_CHANGED, SettingsChanged { keys });
    }
}

fn touches_top_key(keys: &[KeyPath], top: &str) -> bool {
    keys.iter()
        .any(|key| key.first().map(String::as_str) == Some(top))
}

pub fn set_error(key: KeyPath, error: SetError) -> RpcError {
    match error {
        SetError::Broken(error) => RpcError::settings_broken(error),
        SetError::Conflict { file_value } => RpcError::settings_conflict(key, file_value),
        SetError::Edit(error) => RpcError::internal(format!("Can't edit settings.yaml: {error:?}")),
        SetError::Write(error) => RpcError::internal(without_code(&error)),
    }
}

pub async fn identify_repo(
    daemon: Arc<Daemon>,
    params: Option<Value>,
) -> Result<RepoIdentifyResult, RpcError> {
    let path: std::path::PathBuf = field(params.as_ref(), "path")?;
    if !path.is_absolute() || !path.is_dir() {
        return Err(RpcError::bad_folder(&path));
    }
    let (asking, folder) = (Arc::clone(&daemon), path.clone());
    let identified = tokio::task::spawn_blocking(move || {
        let config = asking.config();
        repo_id::identify(&config.git, &config.home, &folder)
    })
    .await;
    match identified {
        Ok(Ok(repo)) => {
            if let Some(repo) = repo.clone() {
                daemon.storage().index().send(Job::Folder { path, repo });
            }
            Ok(RepoIdentifyResult { repo })
        }
        Ok(Err(error)) => Err(RpcError::internal(format!("Can't read the repo: {error}"))),
        Err(error) => Err(RpcError::internal(error.to_string())),
    }
}

pub async fn check_filevault(daemon: Arc<Daemon>) -> Result<FileVaultCheckResult, RpcError> {
    let storage = daemon.storage();
    let mut checked = storage.filevault.subscribe();
    drop(
        checked
            .wait_for(Option::is_some)
            .await
            .map_err(|error| RpcError::internal(error.to_string()))?,
    );
    let mut warned = None;
    storage
        .filevault
        .send_modify(|stored| warned = take_warning(stored));
    let warned = warned.ok_or_else(|| RpcError::internal("The FileVault check didn't run."))?;
    let disk = Arc::clone(&daemon.config().disk_encryption);
    let state = tokio::task::spawn_blocking(move || disk.filevault())
        .await
        .map_err(|error| RpcError::internal(error.to_string()))?;
    Ok(FileVaultCheckResult { state, ..warned })
}

fn take_warning(stored: &mut Option<FileVaultCheckResult>) -> Option<FileVaultCheckResult> {
    let result = *stored;
    if let Some(stored) = stored {
        stored.warn = false;
    }
    result
}
