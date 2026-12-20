use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::Value;
use tako_protocol::storage::RepoId;
use tako_protocol::trust::{RepoTrust, RepoTrustNotice, TrustState};
use tako_protocol::types::Empty;
use tako_protocol::{RpcError, method};
use tokio::sync::mpsc;

use crate::agents::delivery;
use crate::agents::start::StartPlan;
use crate::daemon::Daemon;
use crate::params::field;
use crate::repo_id;
use crate::session_methods::Identified;
use crate::trust::check::{self, Look, Snapshot};
use crate::trust::files::AgentConfig;
use crate::trust::watch::FolderWatcher;
use crate::trust::{Known, lets_config_run, record};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    Opened,
    FilesChanged,
}

pub fn check_folders(daemon: &Arc<Daemon>, identified: &Identified) {
    tokio::spawn(check_all(Arc::clone(daemon), identified.clone()));
}

pub async fn check_all(daemon: Arc<Daemon>, identified: Identified) {
    check_each(daemon, identified, Reason::Opened).await;
}

pub fn check_known(daemon: &Arc<Daemon>) {
    let known = daemon.trust().known_folders();
    tokio::spawn(check_each(Arc::clone(daemon), known, Reason::FilesChanged));
}

async fn check_each(daemon: Arc<Daemon>, identified: Identified, reason: Reason) {
    let checks = identified
        .into_iter()
        .map(|(folder, repo)| check_folder(Arc::clone(&daemon), folder, repo, reason));
    futures::future::join_all(checks).await;
}

pub async fn check_unchecked(daemon: &Arc<Daemon>, identified: &Identified) {
    let unchecked = identified
        .iter()
        .filter(|(folder, _)| daemon.trust().known(folder).is_none())
        .cloned()
        .collect();
    check_all(Arc::clone(daemon), unchecked).await;
}

pub async fn check_folder(
    daemon: Arc<Daemon>,
    folder: PathBuf,
    repo: Option<RepoId>,
    reason: Reason,
) {
    let agents = daemon.agents().repo_config();
    watch(&daemon, &folder, &agents);
    let home = daemon.config().home.clone();
    let (looking_in, looking_for) = (folder.clone(), repo.clone());
    let looked = tokio::task::spawn_blocking(move || {
        check::look(&home, &looking_in, looking_for.as_ref(), &agents)
    })
    .await;
    if let Ok(looked) = looked {
        note(&daemon, &folder, repo, &looked, reason);
    }
}

pub fn check_now(daemon: &Daemon, folder: &Path) {
    let repo = daemon.trust().known(folder).and_then(|known| known.repo);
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
        repo: known.repo.clone(),
        state: known.state,
    };
    if previous.as_ref() != Some(&known) {
        daemon.notify_apps(method::REPO_TRUST_CHANGED, &notice);
        daemon.arms().recheck_permissions();
    }
    let is_new_to_you =
        reason == Reason::Opened || previous.is_none_or(|previous| previous.digest != known.digest);
    if known.state.needs_an_answer() && known.repo.is_some() && is_new_to_you {
        daemon.notify_apps(method::REPO_TRUST_ASKED, &notice);
    }
}

pub async fn get(daemon: Arc<Daemon>, params: Option<Value>) -> Result<RepoTrust, RpcError> {
    let folder: PathBuf = field(params.as_ref(), "folder")?;
    check_session_folder(&daemon, &folder)?;
    let repo = repo_of(&daemon, &folder).await;
    let home = daemon.config().home.clone();
    let without_untrusted = daemon.agents().without_untrusted();
    let agents = daemon.agents().repo_config();
    let (looking_in, looking_for) = (folder.clone(), repo.clone());
    let (looked, report) = tokio::task::spawn_blocking(move || {
        let looked = check::look(&home, &looking_in, looking_for.as_ref(), &agents);
        let warnings = warnings(&without_untrusted, looked.state);
        let report = check::report(&home, &looking_in, looking_for.as_ref(), &looked, warnings);
        (looked, report)
    })
    .await
    .map_err(|error| RpcError::internal(error.to_string()))?;
    note(&daemon, &folder, repo, &looked, Reason::FilesChanged);
    Ok(report)
}

pub async fn set(daemon: Arc<Daemon>, params: Option<Value>) -> Result<Empty, RpcError> {
    let folder: PathBuf = field(params.as_ref(), "folder")?;
    let digest: String = field(params.as_ref(), "digest")?;
    check_session_folder(&daemon, &folder)?;
    let repo = repo_of(&daemon, &folder)
        .await
        .ok_or_else(|| RpcError::not_found("repo", &folder.display().to_string()))?;
    let home = daemon.config().home.clone();
    let agents = daemon.agents().repo_config();
    let (trusting, trusted_repo) = (folder.clone(), repo.clone());
    let written = tokio::task::spawn_blocking(move || {
        trust_files(&home, &trusting, &trusted_repo, &agents, &digest)
    })
    .await
    .map_err(|error| RpcError::internal(error.to_string()))?;
    match written {
        Ok(snapshot) => {
            let trusted = Known {
                repo: Some(repo),
                state: TrustState::Trusted,
                digest: snapshot.digest,
            };
            remember_trusted(&daemon, &folder, trusted);
            Ok(Empty {})
        }
        Err(error) => {
            tokio::spawn(check_folder(daemon, folder, Some(repo), Reason::Opened));
            Err(error)
        }
    }
}

pub fn fit_plan(daemon: &Daemon, folders: &[PathBuf], agent: &str, plan: StartPlan) -> StartPlan {
    let not_trusted = daemon.trust().not_trusted(folders);
    if not_trusted.is_empty() {
        return plan;
    }
    match daemon.agents().untrusted(agent) {
        Some(untrusted) => delivery::apply_for_folders(plan, &untrusted, &not_trusted),
        None => plan,
    }
}

fn trust_files(
    home: &Path,
    folder: &Path,
    repo: &RepoId,
    agents: &[AgentConfig],
    digest: &str,
) -> Result<Snapshot, RpcError> {
    let snapshot = Snapshot::take(folder, agents);
    if snapshot.digest != digest {
        return Err(RpcError::trust_changed(folder, &snapshot.digest));
    }
    if let Some(file) = snapshot.unreadable() {
        return Err(RpcError::internal(format!(
            "tako can't read {}. Fix it, then trust the repo.",
            file.path
        )));
    }
    record::write(home, repo, &snapshot.files)
        .map_err(|error| RpcError::internal(format!("Can't write the trust record: {error}")))?;
    Ok(snapshot)
}

fn remember_trusted(daemon: &Daemon, folder: &Path, trusted: Known) {
    let notice = RepoTrustNotice {
        folder: folder.to_path_buf(),
        repo: trusted.repo.clone(),
        state: trusted.state,
    };
    daemon.trust().remember(folder, trusted);
    daemon.notify_apps(method::REPO_TRUST_CHANGED, notice);
    daemon.arms().recheck_permissions();
}

fn warnings(without_untrusted: &[String], state: TrustState) -> Vec<String> {
    if lets_config_run(state) {
        return Vec::new();
    }
    without_untrusted
        .iter()
        .map(|agent| format!("{agent} may load this repo's own config."))
        .collect()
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

async fn repo_of(daemon: &Daemon, folder: &Path) -> Option<RepoId> {
    if let Some(known) = daemon.trust().known(folder) {
        return known.repo;
    }
    let git = daemon.config().git.clone();
    let folder = folder.to_path_buf();
    tokio::task::spawn_blocking(move || repo_id::identify(&git, &folder).ok().flatten())
        .await
        .ok()
        .flatten()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warns_about_each_agent_with_no_untrusted_field_in_a_repo_you_dont_trust() {
        let agents = ["codex".to_string()];
        assert_eq!(
            warnings(&agents, TrustState::Untrusted),
            ["codex may load this repo's own config."]
        );
        assert!(warnings(&agents, TrustState::Trusted).is_empty());
        assert!(warnings(&agents, TrustState::None).is_empty());
    }
}
