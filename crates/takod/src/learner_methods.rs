use std::env;
use std::path::{Component, Path};
use std::sync::Arc;

use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::learner::{
    Area, LearnerAreaParams, LearnerAreaResult, LearnerClearParams, LearnerClearResult,
    LearnerDebtResult, LearnerGraphParams, LearnerGraphResult, LearnerKnowParams, LearnerMapParams,
    LearnerMapResult, LearnerReadParams, LearnerReminderResult, LearnerReplayResult,
    LearnerReposResult, LearnerStateResult, LearnerWroteParams,
};
use tako_protocol::session::with_a_tilde;
use tako_protocol::storage::RepoId;
use tako_protocol::types::{Empty, SessionId};
use time::OffsetDateTime;

use crate::daemon::Daemon;
use crate::error::without_code;
use crate::learner::concepts::Concepts;
use crate::learner::counter::last_count;
use crate::learner::events::{Event, What};
use crate::learner::map::ReadyToDraw;
use crate::learner::recent_repos;
use crate::loops::stakes;
use crate::params::field;
use crate::{learner, practice, repo_methods, scratch};

const LONGEST_PATH: usize = 4096;

pub async fn area(
    daemon: Arc<Daemon>,
    params: Option<Value>,
) -> Result<LearnerAreaResult, RpcError> {
    let params = LearnerAreaParams {
        area: field(params.as_ref(), "area")?,
    };
    in_the_background(move || {
        let home = &daemon.config().home;
        let known = daemon
            .learner()
            .area(&params.area, OffsetDateTime::now_utc());
        let practice_items = practice::items_about(home, &params.area);
        Ok(match &params.area {
            Area::Code { .. } => LearnerAreaResult {
                practice_items,
                ..known
            },
            Area::Concept { name } => LearnerAreaResult {
                practice_items,
                about: Concepts::read_or_none(home).about(name),
                shows_up: daemon.learner().shows_up_in(name),
                ..known
            },
        })
    })
    .await
}

pub async fn map(daemon: Arc<Daemon>, params: Option<Value>) -> Result<LearnerMapResult, RpcError> {
    let params = LearnerMapParams {
        repo: field(params.as_ref(), "repo")?,
        folder: field(params.as_ref(), "folder")?,
        filter: field(params.as_ref(), "filter")?,
        sort: field(params.as_ref(), "sort")?,
    };
    if repo_methods::newest_folder(&daemon, &params.repo).is_none() {
        return Err(RpcError::not_found("repo", &params.repo.0));
    }
    let high_stakes = stakes::your_paths(&daemon, vec![params.repo.clone()]).await?;
    let (lines, counted) = last_count(&daemon, &params.repo);
    in_the_background(move || {
        let ready = ReadyToDraw {
            lines: &lines,
            counted,
            high_stakes: &high_stakes,
        };
        Ok(daemon.learner().map(&params, ready))
    })
    .await
}

pub async fn repos(daemon: Arc<Daemon>) -> Result<LearnerReposResult, RpcError> {
    in_the_background(move || recent_repos::list(&daemon)).await
}

pub async fn graph(
    daemon: Arc<Daemon>,
    params: Option<Value>,
) -> Result<LearnerGraphResult, RpcError> {
    let params = LearnerGraphParams {
        repo: field(params.as_ref(), "repo")?,
        worked_on: field(params.as_ref(), "worked_on")?,
        show: field(params.as_ref(), "show")?,
        search: field(params.as_ref(), "search")?,
        open: field(params.as_ref(), "open")?,
    };
    in_the_background(move || recent_repos::graph(&daemon, &params)).await
}

pub async fn replay(daemon: Arc<Daemon>) -> Result<LearnerReplayResult, RpcError> {
    in_the_background(move || learner::replay(&daemon)).await
}

async fn in_the_background<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, RpcError> + Send + 'static,
) -> Result<T, RpcError> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| RpcError::internal(error.to_string()))?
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

async fn files_in(
    daemon: &Arc<Daemon>,
    repo: &RepoId,
    path: &str,
) -> Result<Vec<String>, RpcError> {
    let folder = repo_methods::newest_folder(daemon, repo);
    let folder = folder.ok_or_else(|| RpcError::not_found("repo", &repo.0))?;
    let path = path.trim_end_matches('/');
    let inside = format!("{path}/");
    let is_in_it = |file: &str| path.is_empty() || file == path || file.starts_with(&inside);
    let (counted, _) = last_count(daemon, repo);
    let on_the_map = counted.on_the_map().map(|(file, _)| file);
    let on_the_map: Vec<String> = on_the_map
        .filter(|file| is_in_it(file))
        .map(str::to_string)
        .collect();
    if !on_the_map.is_empty() {
        return Ok(on_the_map);
    }
    let listed = daemon
        .file_lists()
        .files(&folder)
        .await
        .map_err(|error| RpcError::internal(without_code(&error)))?;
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
