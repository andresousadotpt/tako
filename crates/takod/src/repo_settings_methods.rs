use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::repo_settings::{RepoSetting, RepoSettings, RepoSettingsList};
use tako_protocol::storage::{RepoId, SettingsSetParams};
use tako_protocol::types::Empty;

use crate::arm_file_methods::read_definitions;
use crate::daemon::Daemon;
use crate::definitions::Places;
use crate::learning::LEARNING_DIAL;
use crate::loops::cast::find_loop;
use crate::loops::choice::AUTO;
use crate::loops::start::DEFAULT_LOOP;
use crate::params::field;
use crate::{repo_methods, repo_settings, storage};

pub async fn list(daemon: Arc<Daemon>) -> Result<RepoSettingsList, RpcError> {
    let home = daemon.config().home.clone();
    let repos = repo_methods::yours(&daemon);
    let read = move || {
        let repos = repos.into_iter();
        repos.map(|listed| read_one(&home, listed.repo)).collect()
    };
    let repos = tokio::task::spawn_blocking(read)
        .await
        .map_err(|error| RpcError::internal(error.to_string()))?;
    Ok(RepoSettingsList { repos })
}

fn read_one(home: &Path, repo: RepoId) -> RepoSettings {
    let (values, error) = match repo_settings::read(home, &repo) {
        Ok((_, values)) => (values, None),
        Err(error) => (Value::Null, Some(error)),
    };
    RepoSettings {
        repo,
        learning_dial: values[LEARNING_DIAL].clone(),
        default_loop: values[DEFAULT_LOOP].clone(),
        error,
    }
}

pub async fn set(daemon: Arc<Daemon>, params: Option<Value>) -> Result<Empty, RpcError> {
    let repo: RepoId = field(params.as_ref(), "repo")?;
    let shown: Value = field(params.as_ref(), "shown")?;
    let setting: RepoSetting = serde_json::from_value(params.unwrap_or_default())
        .map_err(|_| RpcError::invalid_params("value"))?;
    let listed = repo_methods::one_of_yours(&daemon, &repo)?;
    if let RepoSetting::DefaultLoop(Some(name)) = &setting {
        check_the_loop(&daemon, listed.folders, name).await?;
    }
    let change = SettingsSetParams {
        key: vec![key(&setting).to_string()],
        value: setting.value(),
        shown,
    };
    let home = daemon.config().home.clone();
    tokio::task::spawn_blocking(move || {
        repo_settings::set(&home, &repo, &change)
            .map_err(|error| storage::set_error(change.key, error))
    })
    .await
    .unwrap_or_else(|error| Err(RpcError::internal(error.to_string())))?;
    Ok(Empty {})
}

fn key(setting: &RepoSetting) -> &'static str {
    match setting {
        RepoSetting::LearningDial(_) => LEARNING_DIAL,
        RepoSetting::DefaultLoop(_) => DEFAULT_LOOP,
    }
}

async fn check_the_loop(
    daemon: &Arc<Daemon>,
    folders: Vec<PathBuf>,
    name: &str,
) -> Result<(), RpcError> {
    if name == AUTO {
        return Ok(());
    }
    let loops = read_definitions(daemon, folders, Places::read_loops).await?;
    match find_loop(&loops, name) {
        Some(Ok(_)) => Ok(()),
        Some(Err(_)) | None => Err(RpcError::not_found("loop", name)),
    }
}
