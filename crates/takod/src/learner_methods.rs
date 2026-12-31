use std::env;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::learner::{
    LearnerAreaParams, LearnerAreaResult, LearnerClearParams, LearnerClearResult,
    LearnerDebtResult, LearnerKnowParams, LearnerReadParams, LearnerReminderResult,
    LearnerStateResult, LearnerWroteParams,
};
use tako_protocol::session::with_a_tilde;
use tako_protocol::storage::RepoId;
use tako_protocol::types::{Empty, SessionId};
use time::OffsetDateTime;

use crate::daemon::Daemon;
use crate::error::without_code;
use crate::learner::events::{Event, What};
use crate::params::field;
use crate::{learner, scratch};

const LONGEST_PATH: usize = 4096;

pub fn area(daemon: &Daemon, params: Option<&Value>) -> Result<LearnerAreaResult, RpcError> {
    let params = LearnerAreaParams {
        area: field(params, "area")?,
    };
    Ok(daemon
        .learner()
        .area(&params.area, OffsetDateTime::now_utc()))
}

pub async fn know(daemon: Arc<Daemon>, params: Option<Value>) -> Result<Empty, RpcError> {
    let params = LearnerKnowParams {
        repo: field(params.as_ref(), "repo")?,
        path: field(params.as_ref(), "path")?,
        undo: field(params.as_ref(), "undo")?,
    };
    let files = files_in(&daemon, &params.repo, &params.path).await?;
    let event = Event::now(What::YouKnow { undo: params.undo }).about(files);
    learner::save(&daemon, Some(&params.repo), event)?;
    Ok(Empty {})
}

pub fn read(daemon: &Arc<Daemon>, params: Option<&Value>) -> Result<Empty, RpcError> {
    let params = LearnerReadParams {
        session: field(params, "session")?,
        repo: field(params, "repo")?,
        path: field(params, "path")?,
    };
    let LearnerReadParams {
        session,
        repo,
        path,
    } = &params;
    let keeps_it = keeps_what_you_do(daemon, session, repo, path)?;
    let file = daemon.session_file(session)?;
    if keeps_it
        && !daemon
            .learner()
            .was_just_read(repo, path, file.of_session())
    {
        let read = in_this_task(daemon, session, What::Read, path);
        learner::save(daemon, Some(repo), read)?;
    }
    Ok(Empty {})
}

pub fn wrote(daemon: &Arc<Daemon>, params: Option<&Value>) -> Result<Empty, RpcError> {
    let params = LearnerWroteParams {
        session: field(params, "session")?,
        repo: field(params, "repo")?,
        path: field(params, "path")?,
        lines: field(params, "lines")?,
    };
    let LearnerWroteParams {
        session,
        repo,
        path,
        lines,
    } = &params;
    if keeps_what_you_do(daemon, session, repo, path)? && *lines > 0 {
        let wrote = What::Wrote { lines: *lines };
        let wrote = in_this_task(daemon, session, wrote, path);
        learner::save(daemon, Some(repo), wrote)?;
    }
    Ok(Empty {})
}

pub fn debt(daemon: &Daemon) -> LearnerDebtResult {
    daemon.learner().debt(&daemon.sessions_made_at())
}

pub async fn clear(
    daemon: Arc<Daemon>,
    params: Option<Value>,
) -> Result<LearnerClearResult, RpcError> {
    let params = LearnerClearParams {
        debt: field(params.as_ref(), "debt")?,
        text: field(params.as_ref(), "text")?,
        is_second: field(params.as_ref(), "is_second")?,
        seconds: field(params.as_ref(), "seconds")?,
    };
    learner::clear::explain(&daemon, &params).await
}

pub fn state(daemon: &Daemon) -> LearnerStateResult {
    LearnerStateResult {
        knows_you: daemon.learner().knows_you(),
    }
}

pub fn reminder(
    daemon: &Daemon,
    params: Option<&Value>,
) -> Result<LearnerReminderResult, RpcError> {
    let session: SessionId = field(params, "session")?;
    let reminder = learner::reminder::for_session(daemon, &session)?;
    Ok(LearnerReminderResult { reminder })
}

pub fn reminded(daemon: &Daemon, params: Option<&Value>) -> Result<Empty, RpcError> {
    let session: SessionId = field(params, "session")?;
    learner::reminder::shown(daemon, &session)?;
    Ok(Empty {})
}

pub fn reset(daemon: &Arc<Daemon>) -> Result<Empty, RpcError> {
    learner::reset(daemon).map_err(|cant| {
        tracing::warn!(folder = %cant.folder.display(), error = %cant.error, "can't reset the learner model");
        let folder = with_a_tilde(&cant.folder, env::home_dir().as_deref());
        RpcError::internal(format!("A file in {folder} can't be deleted."))
    })?;
    Ok(Empty {})
}

fn keeps_what_you_do(
    daemon: &Daemon,
    session: &SessionId,
    repo: &RepoId,
    path: &str,
) -> Result<bool, RpcError> {
    let stays_inside = Path::new(path)
        .components()
        .all(|part| matches!(part, Component::Normal(_)));
    if path.is_empty() || path.len() > LONGEST_PATH || !stays_inside {
        return Err(RpcError::invalid_params("path"));
    }
    let file = daemon.session_file(session)?;
    let entry = file.repos.iter().rfind(|entry| entry.repo == *repo);
    let entry = entry.ok_or_else(|| RpcError::not_found("repo", &repo.0))?;
    Ok(!scratch::holds(&daemon.config().home, &entry.folder))
}

fn in_this_task(daemon: &Daemon, session: &SessionId, what: What, path: &str) -> Event {
    let task = daemon.task(session).map(|task| task.task);
    Event::now(what)
        .about(vec![path.to_string()])
        .in_task(session, task)
}

async fn files_in(daemon: &Daemon, repo: &RepoId, path: &str) -> Result<Vec<String>, RpcError> {
    let folder = folder_of(daemon, repo).ok_or_else(|| RpcError::not_found("repo", &repo.0))?;
    let listed = daemon
        .file_lists()
        .files(&folder)
        .await
        .map_err(|error| RpcError::internal(without_code(&error)))?;
    let path = path.trim_end_matches('/');
    let inside = format!("{path}/");
    let is_in_it = |file: &str| path.is_empty() || file == path || file.starts_with(&inside);
    let files = listed.paths.iter().map(AsRef::as_ref);
    let files: Vec<String> = files
        .filter(|file| is_in_it(file))
        .map(str::to_string)
        .collect();
    if files.is_empty() {
        return Err(RpcError::not_found("path", path));
    }
    Ok(files)
}

fn folder_of(daemon: &Daemon, repo: &RepoId) -> Option<PathBuf> {
    let repos = daemon.list_repos().repos;
    let own = repos.into_iter().find(|listed| listed.repo == *repo)?;
    own.folders.into_iter().find(|folder| folder.is_dir())
}
