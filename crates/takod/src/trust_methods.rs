pub mod arm;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::Value;
use tako_protocol::arm::ArmId;
use tako_protocol::repo_or_folder::RepoOrFolder;
use tako_protocol::storage::RepoId;
use tako_protocol::trust::{
    RepoTrust, RepoTrustFile, RepoTrustNotice, TrustItem, TrustPlace, TrustState,
};
use tako_protocol::types::Empty;
use tako_protocol::{RpcError, method};
use tokio::sync::mpsc;

use crate::bots;
use crate::daemon::Daemon;
use crate::folder_id;
use crate::params::field;
use crate::schedules;
use crate::session_methods::{FolderRepos, identify_folders};
use crate::trust::change::{self, Compared};
use crate::trust::check::{self, Look, Snapshot};
use crate::trust::files::{AgentConfig, ConfigFile};
use crate::trust::watch::FolderWatcher;
use crate::trust::{Known, record, shown, summary};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    Opened,
    FilesChanged,
}

pub fn check_folders(daemon: &Arc<Daemon>, repos: &FolderRepos) {
    tokio::spawn(check_all(Arc::clone(daemon), repos.clone()));
}

pub async fn check_all(daemon: Arc<Daemon>, repos: FolderRepos) {
    check_each(daemon, repos, Reason::Opened).await;
}

pub fn check_known(daemon: &Arc<Daemon>) {
    let known = daemon.trust().known_folders();
    tokio::spawn(check_each(Arc::clone(daemon), known, Reason::FilesChanged));
}

async fn check_each(daemon: Arc<Daemon>, repos: FolderRepos, reason: Reason) {
    let checks = repos
        .into_iter()
        .map(|(folder, repo)| check_folder(Arc::clone(&daemon), folder, repo, reason));
    futures::future::join_all(checks).await;
}

pub async fn check_unchecked(daemon: &Arc<Daemon>, repos: &FolderRepos) {
    let unchecked = repos
        .iter()
        .filter(|(folder, _)| daemon.trust().known(folder).is_none())
        .cloned()
        .collect();
    check_all(Arc::clone(daemon), unchecked).await;
}

pub async fn check_folders_never_checked(daemon: &Arc<Daemon>, folders: &[PathBuf]) {
    let never_checked: Vec<PathBuf> = folders
        .iter()
        .filter(|folder| daemon.trust().known(folder).is_none())
        .cloned()
        .collect();
    if never_checked.is_empty() {
        return;
    }
    let identified = identify_folders(daemon, never_checked).await;
    check_all(Arc::clone(daemon), identified.repos).await;
}

pub async fn check_folder(
    daemon: Arc<Daemon>,
    folder: PathBuf,
    repo: Option<RepoId>,
    reason: Reason,
) {
    let agents = daemon.agents().repo_config();
    watch(&daemon, &folder, &agents);
    let (checking, looking_in) = (Arc::clone(&daemon), folder.clone());
    let looked = tokio::task::spawn_blocking(move || {
        let repo = repo_now(&checking, &looking_in, repo);
        let home = &checking.config().home;
        let looked = check::look(home, &looking_in, repo.as_ref(), &agents);
        (repo, looked)
    })
    .await;
    if let Ok((repo, looked)) = looked {
        note(&daemon, &folder, repo, &looked, reason);
    }
}

pub fn check_now(daemon: &Daemon, folder: &Path) {
    let known = daemon.trust().known(folder);
    let repo = repo_now(daemon, folder, known.and_then(|known| known.repo));
    let agents = daemon.agents().repo_config();
    let looked = check::look(&daemon.config().home, folder, repo.as_ref(), &agents);
    note(daemon, folder, repo, &looked, Reason::FilesChanged);
}

fn note(daemon: &Daemon, folder: &Path, repo: Option<RepoId>, looked: &Look, reason: Reason) {
    let known = Known {
        repo,
        state: looked.state,
        digest: looked.snapshot.digest.clone(),
    };
    daemon.trust().follow_links(folder, &looked.snapshot.linked);
    let previous = daemon.trust().remember(folder, known.clone());
    let notice = RepoTrustNotice {
        folder: folder.to_path_buf(),
        arm: None,
        repo: known.repo.clone(),
        state: known.state,
    };
    if previous.as_ref() != Some(&known) {
        daemon.notify_apps(method::REPO_TRUST_CHANGED, &notice);
        daemon.arms().recheck_permissions();
        daemon.language_servers().check_all();
        schedules::changed(daemon);
        bots::changed(daemon);
    }
    let is_new_to_you =
        reason == Reason::Opened || previous.is_none_or(|previous| previous.digest != known.digest);
    if known.state.needs_an_answer() && known.repo.is_some() && is_new_to_you {
        daemon.notify_apps(method::REPO_TRUST_ASKED, &notice);
    }
}

pub async fn get(daemon: Arc<Daemon>, params: Option<Value>) -> Result<RepoTrust, RpcError> {
    match place(params.as_ref())? {
        TrustPlace::Arm(arm) => arm::get(&daemon, &arm).await,
        TrustPlace::Folder(folder) => get_folder(&daemon, folder).await,
    }
}

async fn get_folder(daemon: &Arc<Daemon>, folder: PathBuf) -> Result<RepoTrust, RpcError> {
    check_session_folder(daemon, &folder)?;
    let repo = repo_of(daemon, &folder).await;
    let home = daemon.config().home.clone();
    let agents = daemon.agents().repo_config();
    let (looking_in, looking_for) = (folder.clone(), repo.clone());
    let (looked, report) = in_background(move || {
        let looked = check::look(&home, &looking_in, looking_for.as_ref(), &agents);
        let report = check::report(&home, &looking_in, looking_for.as_ref(), &looked, &agents);
        (looked, report)
    })
    .await?;
    note(daemon, &folder, repo, &looked, Reason::FilesChanged);
    Ok(report)
}

pub async fn get_file(
    daemon: Arc<Daemon>,
    params: Option<Value>,
) -> Result<RepoTrustFile, RpcError> {
    let path: String = field(params.as_ref(), "path")?;
    let digest: String = field(params.as_ref(), "digest")?;
    let runs = match place(params.as_ref())? {
        TrustPlace::Arm(arm) => {
            arm::with_file(&daemon, &arm, &digest, path.clone(), |file, state| {
                file_in_full(file, state)
            })
            .await?
        }
        TrustPlace::Folder(folder) => {
            get_folder_file(&daemon, folder, &digest, path.clone()).await?
        }
    };
    runs.ok_or_else(|| RpcError::not_found("config file", &path))
}

async fn get_folder_file(
    daemon: &Arc<Daemon>,
    folder: PathBuf,
    digest: &str,
    path: String,
) -> Result<Option<RepoTrustFile>, RpcError> {
    check_session_folder(daemon, &folder)?;
    let repo = repo_of(daemon, &folder).await;
    let home = daemon.config().home.clone();
    let agents = daemon.agents().repo_config();
    let digest = digest.to_string();
    in_background(move || {
        let looked = check::look(&home, &folder, repo.as_ref(), &agents);
        refuse_a_change(&folder, &looked.snapshot, &digest)?;
        let compared = check::compared(&home, repo.as_ref(), &looked, &agents, &path);
        Ok(match compared {
            Some(compared) => file_in_full(compared, looked.state),
            None => {
                let file = looked.snapshot.file(&path);
                file.map(|file| text_in_full(file, RepoOrFolder::of(repo.as_ref())))
            }
        })
    })
    .await?
}

fn file_in_full(compared: Compared, state: TrustState) -> Option<RepoTrustFile> {
    if state != TrustState::Changed {
        let own = compared.own;
        return compared.after.map(|file| text_in_full(file, own));
    }
    Some(RepoTrustFile {
        runs: shown::runs(change::change(compared).lines),
    })
}

fn text_in_full(file: &ConfigFile, own: RepoOrFolder) -> RepoTrustFile {
    let TrustItem { lines, .. } = summary::item(file, own);
    RepoTrustFile {
        runs: shown::unchanged_run(&lines),
    }
}

pub async fn set(daemon: Arc<Daemon>, params: Option<Value>) -> Result<Empty, RpcError> {
    let digest: String = field(params.as_ref(), "digest")?;
    match place(params.as_ref())? {
        TrustPlace::Arm(arm) => arm::set(&daemon, &arm, digest).await?,
        TrustPlace::Folder(folder) => set_folder(daemon, folder, digest).await?,
    }
    Ok(Empty {})
}

async fn set_folder(daemon: Arc<Daemon>, folder: PathBuf, digest: String) -> Result<(), RpcError> {
    check_session_folder(&daemon, &folder)?;
    let repo = repo_of(&daemon, &folder)
        .await
        .ok_or_else(|| RpcError::not_found("repo", &folder.display().to_string()))?;
    let agents = daemon.agents().repo_config();
    let changing = Arc::clone(&daemon);
    let (trusting, trusted_repo) = (folder.clone(), repo.clone());
    let written = in_background(move || {
        let home = &changing.config().home;
        changing
            .trust()
            .change_records(|| trust_files(home, &trusting, &trusted_repo, &agents, &digest))
    })
    .await?;
    match written {
        Ok(snapshot) => {
            let trusted = Known {
                repo: Some(repo),
                state: TrustState::Trusted,
                digest: snapshot.digest,
            };
            remember_trusted(&daemon, &folder, trusted);
            Ok(())
        }
        Err(error) => {
            tokio::spawn(check_folder(daemon, folder, Some(repo), Reason::Opened));
            Err(error)
        }
    }
}

fn place(params: Option<&Value>) -> Result<TrustPlace, RpcError> {
    let arm: Option<ArmId> = field(params, "arm")?;
    match arm {
        Some(arm) => Ok(TrustPlace::Arm(arm)),
        None => field(params, "folder").map(TrustPlace::Folder),
    }
}

async fn in_background<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, RpcError> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| RpcError::internal(error.to_string()))
}

fn trust_files(
    home: &Path,
    folder: &Path,
    repo: &RepoId,
    agents: &[AgentConfig],
    digest: &str,
) -> Result<Snapshot, RpcError> {
    let snapshot = Snapshot::take(home, folder, agents);
    refuse_a_change(folder, &snapshot, digest)?;
    if let Some(file) = snapshot.unreadable() {
        return Err(cant_read(file));
    }
    record::write(home, repo, &snapshot.files)
        .map_err(|error| RpcError::internal(format!("Can't write the trust record: {error}")))?;
    Ok(snapshot)
}

fn refuse_a_change(folder: &Path, snapshot: &Snapshot, digest: &str) -> Result<(), RpcError> {
    if snapshot.digest == digest {
        return Ok(());
    }
    Err(RpcError::trust_changed(folder, None, &snapshot.digest))
}

fn cant_read(file: &ConfigFile) -> RpcError {
    RpcError::internal(format!(
        "tako can't read {}. Fix it, then trust the config.",
        file.path
    ))
}

fn remember_trusted(daemon: &Daemon, folder: &Path, trusted: Known) {
    let notice = RepoTrustNotice {
        folder: folder.to_path_buf(),
        arm: None,
        repo: trusted.repo.clone(),
        state: trusted.state,
    };
    daemon.trust().remember(folder, trusted);
    daemon.notify_apps(method::REPO_TRUST_CHANGED, notice);
    daemon.arms().recheck_permissions();
    daemon.language_servers().check_all();
}

fn check_session_folder(daemon: &Daemon, folder: &Path) -> Result<(), RpcError> {
    let is_open = daemon
        .list_sessions()
        .sessions
        .iter()
        .any(|session| session.folders.iter().any(|open| open == folder));
    if is_open {
        Ok(())
    } else {
        Err(RpcError::not_found(
            "session folder",
            &folder.display().to_string(),
        ))
    }
}

pub async fn repo_of(daemon: &Arc<Daemon>, folder: &Path) -> Option<RepoId> {
    let known = daemon.trust().known(folder);
    let known_repo = known.as_ref().and_then(|known| known.repo.clone());
    let (asking, asked, last) = (Arc::clone(daemon), folder.to_path_buf(), known_repo.clone());
    let repo = tokio::task::spawn_blocking(move || repo_now(&asking, &asked, last))
        .await
        .ok()
        .flatten();
    if known.is_some() && repo != known_repo {
        let (daemon, folder) = (Arc::clone(daemon), folder.to_path_buf());
        check_folder(daemon, folder, repo.clone(), Reason::FilesChanged).await;
    }
    repo
}

pub fn repo_now(daemon: &Daemon, folder: &Path, last: Option<RepoId>) -> Option<RepoId> {
    let config = daemon.config();
    last.filter(|repo| !repo.is_a_folder())
        .or_else(|| folder_id::repo_or_folder(&config.git, &config.home, folder))
}

fn watch(daemon: &Arc<Daemon>, folder: &Path, agents: &[AgentConfig]) {
    let agent_paths: Vec<String> = agents
        .iter()
        .flat_map(|agent| agent.paths.iter().cloned())
        .collect();
    daemon.trust().watch(folder, &agent_paths, || {
        start_watcher(Arc::downgrade(daemon))
    });
}

fn start_watcher(daemon: std::sync::Weak<Daemon>) -> Option<FolderWatcher> {
    let (changed, mut changes) = mpsc::unbounded_channel();
    let watcher = FolderWatcher::start(changed)
        .inspect_err(|error| tracing::error!(%error, "can't watch repo config"))
        .ok()?;
    tokio::spawn(async move {
        while let Some(folder) = changes.recv().await {
            let Some(daemon) = daemon.upgrade() else {
                return;
            };
            let repo = daemon.trust().known(&folder).and_then(|known| known.repo);
            check_folder(daemon, folder, repo, Reason::FilesChanged).await;
        }
    });
    Some(watcher)
}
