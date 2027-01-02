use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::model::SessionSetModelParams;
use tako_protocol::notifier::About;
use tako_protocol::session::{
    ArmState, SessionAddFolderParams, SessionAddFolderResult, SessionArm, SessionGetParams,
    SessionInfo, SessionRenameParams,
};
use tako_protocol::storage::RepoId;
use tako_protocol::trust::ArmConfig;
use tako_protocol::types::{Empty, SessionId, SessionOpenParams, SessionOpenResult};
use tako_protocol::worktree::GitFailedData;

use crate::arms;
use crate::comeback_methods;
use crate::daemon::Daemon;
use crate::folder_id;
use crate::git::arm_repo::Refusal;
use crate::index::Job;
use crate::mode_methods;
use crate::params::field;
use crate::plain_folders;
use crate::scratch;
use crate::sessions::check_folders;
use crate::sessions::file::{ArmRecord, SessionFile};
use crate::sessions::pull_request::PullRequestRecord;
use crate::sessions::title;
use crate::trust_methods;

pub type FolderRepos = Vec<(PathBuf, Option<RepoId>)>;

#[derive(Debug, Clone, Default)]
pub struct Identified {
    pub repos: FolderRepos,
    plain: BTreeSet<PathBuf>,
    refusal: Option<Refusal>,
}

impl Identified {
    pub fn repo_of(&self, folder: &Path) -> Option<&RepoId> {
        let found = self.repos.iter().find(|(one, _)| one == folder);
        found.and_then(|(_, repo)| repo.as_ref())
    }

    pub fn is_plain(&self, folder: &Path) -> bool {
        self.plain.contains(folder)
    }

    pub fn why_git_doesnt_run(&self) -> Option<RpcError> {
        self.refusal.as_ref().map(|refusal| {
            RpcError::git_failed(GitFailedData {
                command: None,
                exit: None,
                output: refusal.to_string(),
                repo: None,
            })
        })
    }

    pub fn of(git: &Path, home: &Path, folders: Vec<PathBuf>) -> Identified {
        let mut identified = Identified::default();
        for folder in folders {
            let identity = folder_id::identify(git, home, &folder);
            if identity.as_ref().is_some_and(|identity| identity.is_plain) {
                identified.plain.insert(folder.clone());
            }
            if identity.is_none() && identified.refusal.is_none() {
                identified.refusal = folder_id::why_git_doesnt_run(git, home, &folder);
            }
            let repo = identity.map(|identity| identity.repo);
            identified.repos.push((folder, repo));
        }
        identified
    }
}

pub fn info(daemon: &Daemon, file: &SessionFile) -> SessionInfo {
    SessionInfo {
        session: file.session.clone(),
        title: title::of(file),
        folders: file.folders.clone(),
        scratch: scratch::own_folder(&daemon.config().home, file),
        repos: file.repos.clone(),
        mode: file.mode,
        only_reads: file.only_reads.clone(),
        model: file.model.clone(),
        arms: file
            .arms
            .iter()
            .map(|record| arm_info(daemon, &file.session, record))
            .collect(),
        first_message: file.first_message.clone(),
        task: daemon.task(&file.session),
        pull_request: file.pull_request.as_ref().map(PullRequestRecord::shown),
    }
}

fn arm_info(daemon: &Daemon, session: &SessionId, record: &ArmRecord) -> SessionArm {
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
        your_folder: record.your_folder().map(Path::to_path_buf),
        state,
        mode: live.mode,
        model: live.model,
        paused: live.paused,
        in_turn: live.in_turn,
        waits_for: live.waits_for,
        waits_for_fetch: live.waits_for_fetch,
        failure: record.failure.clone(),
        goes_on: state == ArmState::Failed && !record.queue.is_empty(),
        has_agent_session: record.has_agent_session(),
        prompt_waits: !record.queue.is_empty(),
        config: match state {
            ArmState::Running | ArmState::Failed => daemon.trust().arm_config(&record.arm),
            ArmState::Attached | ArmState::Stopped => ArmConfig::On,
        },
        usage: daemon.usage().of(session, &record.arm),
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
    let repo = identified.repos.first().and_then(|(_, repo)| repo.clone());
    trust_methods::check_folders(&daemon, &identified.repos);
    let mut had_only_scratch = false;
    let changed = daemon.change_session(&params.session, |file| {
        let scratch = scratch::own_folder(&daemon.config().home, file);
        had_only_scratch = scratch.is_some_and(|scratch| file.folders == [scratch]);
        if !file.folders.contains(&params.folder) {
            file.folders.push(params.folder.clone());
        }
        file.add_repos(&identified.repos);
    });
    if let Some(file) = changed.filter(|file| had_only_scratch && file.folders.len() > 1) {
        arms::say_a_folder_was_added(&daemon, &file, &params.folder);
    }
    fit_the_mode(&daemon, &params.session).await;
    let session = params.session;
    tokio::spawn(async move { plain_folders::save_copies(&daemon, &session).await });
    Ok(SessionAddFolderResult { repo })
}

pub async fn open(
    daemon: Arc<Daemon>,
    params: Option<Value>,
) -> Result<SessionOpenResult, RpcError> {
    let params = SessionOpenParams {
        folders: field(params.as_ref(), "folders")?,
        model: field(params.as_ref(), "model")?,
        new: field::<Option<bool>>(params.as_ref(), "new")?.unwrap_or_default(),
    };
    let opening = Arc::clone(&daemon);
    let session = in_background(move || {
        if params.folders.is_empty() {
            opening.open_session_with_no_folder(params.model)
        } else if params.new {
            opening.open_new_session(params.folders, params.model)
        } else {
            opening.open_session(params.folders, params.model)
        }
    })
    .await??;
    let file = daemon.session_file(&session)?;
    opened(&daemon, session.clone());
    let shown = daemon.show_in_app(About::Session(session.clone())).await;
    Ok(SessionOpenResult {
        session,
        shown,
        scratch: scratch::own_folder(&daemon.config().home, &file),
    })
}

pub async fn in_background<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, RpcError> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| RpcError::internal(error.to_string()))
}

async fn fit_the_mode(daemon: &Arc<Daemon>, session: &SessionId) {
    let (looking, looked_at) = (Arc::clone(daemon), session.clone());
    let fitted = in_background(move || looking.fit_the_mode(&looked_at)).await;
    if let Ok(Some(mode)) = fitted {
        mode_methods::tell_arms_later(daemon, session, mode);
    }
}

pub fn opened(daemon: &Arc<Daemon>, session: SessionId) {
    let daemon = Arc::clone(daemon);
    tokio::spawn(async move {
        let Ok(file) = daemon.session_file(&session) else {
            return;
        };
        let _ = scratch::require(&daemon.config().home, &file);
        let identified = identify_folders(&daemon, file.folders.clone()).await;
        daemon.add_repos(&session, &identified.repos);
        let (saving, saved) = (Arc::clone(&daemon), session.clone());
        tokio::spawn(async move { plain_folders::save_copies(&saving, &saved).await });
        trust_methods::check_all(Arc::clone(&daemon), identified.repos.clone()).await;
        comeback_methods::restore_queued_arms(&daemon, &file, &identified).await;
    });
}

pub async fn identify_folders_of(
    daemon: &Daemon,
    file: &SessionFile,
) -> Result<Identified, RpcError> {
    scratch::require(&daemon.config().home, file)?;
    Ok(identify_folders(daemon, file.folders.clone()).await)
}

pub async fn identify_folders(daemon: &Daemon, folders: Vec<PathBuf>) -> Identified {
    let config = daemon.config();
    let (git, home) = (config.git.clone(), config.home.clone());
    let identified = tokio::task::spawn_blocking(move || Identified::of(&git, &home, folders))
        .await
        .unwrap_or_default();
    save_repo_ids(daemon, &identified.repos);
    identified
}

fn save_repo_ids(daemon: &Daemon, repos: &FolderRepos) {
    for (folder, repo) in repos {
        if let Some(repo) = repo.as_ref().filter(|repo| !repo.is_a_folder()) {
            daemon.storage().index().send(Job::Folder {
                path: folder.clone(),
                repo: repo.clone(),
            });
        }
    }
}
