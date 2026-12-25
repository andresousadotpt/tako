use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::model::SessionSetModelParams;
use tako_protocol::session::{
    ArmState, SessionAddFolderParams, SessionAddFolderResult, SessionArm, SessionGetParams,
    SessionInfo, SessionRenameParams,
};
use tako_protocol::storage::RepoId;
use tako_protocol::trust::ArmConfig;
use tako_protocol::types::{Empty, SessionId};

use crate::comeback_methods;
use crate::daemon::Daemon;
use crate::folder_id;
use crate::index::Job;
use crate::params::field;
use crate::sessions::check_folders;
use crate::sessions::file::{ArmRecord, SessionFile};
use crate::sessions::pull_request::PullRequestRecord;
use crate::sessions::title;
use crate::trust_methods;

pub type Identified = Vec<(PathBuf, Option<RepoId>)>;

pub fn info(daemon: &Daemon, file: &SessionFile) -> SessionInfo {
    SessionInfo {
        session: file.session.clone(),
        title: title::of(file),
        folders: file.folders.clone(),
        repos: file.repos.clone(),
        mode: file.mode,
        model: file.model.clone(),
        arms: file
            .arms
            .iter()
            .map(|record| arm_info(daemon, record))
            .collect(),
        first_message: file.first_message.clone(),
        task: daemon.task(&file.session),
        pull_request: file.pull_request.as_ref().map(PullRequestRecord::shown),
    }
}

fn arm_info(daemon: &Daemon, record: &ArmRecord) -> SessionArm {
    let state = if daemon.arms().is_attached(&record.arm) {
        ArmState::Attached
    } else if daemon.arms().is_running(&record.arm) {
        ArmState::Running
    } else if record.failure.is_some() {
        ArmState::Failed
    } else {
        ArmState::Stopped
    };
    let live = daemon.arms().live_state(&record.arm).unwrap_or_default();
    SessionArm {
        arm: record.arm.clone(),
        agent: record.agent.clone(),
        repo: record.repo.clone(),
        worktree: record.worktree_folder().map(Path::to_path_buf),
        branch: record.branch().map(str::to_string),
        state,
        mode: live.mode,
        model: live.model,
        paused: live.paused,
        in_turn: live.in_turn,
        failure: record.failure.clone(),
        goes_on: state == ArmState::Failed && !record.queue.is_empty(),
        has_agent_session: record.has_agent_session(),
        prompt_waits: !record.queue.is_empty(),
        config: match state {
            ArmState::Running | ArmState::Failed => daemon.trust().arm_config(&record.arm),
            ArmState::Attached | ArmState::Stopped => ArmConfig::On,
        },
    }
}

pub fn get(daemon: &Daemon, params: Option<&Value>) -> Result<SessionInfo, RpcError> {
    let params = SessionGetParams {
        session: field(params, "session")?,
    };
    let file = daemon.session_file(&params.session)?;
    Ok(info(daemon, &file))
}

pub fn set_model(daemon: &Daemon, params: Option<&Value>) -> Result<Empty, RpcError> {
    let params = SessionSetModelParams {
        session: field(params, "session")?,
        model: field(params, "model")?,
    };
    daemon.session_file(&params.session)?;
    daemon.change_session(&params.session, |file| file.model = params.model);
    Ok(Empty {})
}

pub fn rename(daemon: &Daemon, params: Option<&Value>) -> Result<Empty, RpcError> {
    let params = SessionRenameParams {
        session: field(params, "session")?,
        title: field(params, "title")?,
    };
    daemon.rename_session(&params.session, &params.title)?;
    Ok(Empty {})
}

pub async fn add_folder(
    daemon: Arc<Daemon>,
    params: Option<Value>,
) -> Result<SessionAddFolderResult, RpcError> {
    let params = SessionAddFolderParams {
        session: field(params.as_ref(), "session")?,
        folder: field(params.as_ref(), "folder")?,
    };
    check_folders(std::slice::from_ref(&params.folder))?;
    daemon.session_file(&params.session)?;
    let identified = identify_folders(&daemon, vec![params.folder.clone()]).await;
    let repo = identified.first().and_then(|(_, repo)| repo.clone());
    trust_methods::check_folders(&daemon, &identified);
    daemon.change_session(&params.session, |file| {
        if !file.folders.contains(&params.folder) {
            file.folders.push(params.folder.clone());
        }
        file.add_repos(&identified);
    });
    Ok(SessionAddFolderResult { repo })
}

pub fn opened(daemon: &Arc<Daemon>, session: SessionId) {
    let daemon = Arc::clone(daemon);
    tokio::spawn(async move {
        let Ok(file) = daemon.session_file(&session) else {
            return;
        };
        let identified = identify_folders(&daemon, file.folders.clone()).await;
        daemon.add_repos(&session, &identified);
        trust_methods::check_all(Arc::clone(&daemon), identified.clone()).await;
        comeback_methods::restore_queued_arms(&daemon, &file, &identified).await;
    });
}

pub async fn identify_folders(daemon: &Daemon, folders: Vec<PathBuf>) -> Identified {
    let config = daemon.config();
    let (git, home) = (config.git.clone(), config.home.clone());
    let identified: Identified = tokio::task::spawn_blocking(move || {
        folders
            .into_iter()
            .map(|folder| {
                let repo = folder_id::identify_repo(&git, &home, &folder)
                    .ok()
                    .flatten();
                (folder, repo)
            })
            .collect()
    })
    .await
    .unwrap_or_default();
    save_repo_ids(daemon, &identified);
    identified
}

fn save_repo_ids(daemon: &Daemon, identified: &Identified) {
    for (folder, repo) in identified {
        if let Some(repo) = repo {
            daemon.storage().index().send(Job::Folder {
                path: folder.clone(),
                repo: repo.clone(),
            });
        }
    }
}
