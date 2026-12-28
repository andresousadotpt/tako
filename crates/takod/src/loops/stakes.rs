use std::sync::Arc;

use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::storage::RepoId;
use tako_protocol::task::{Stakes, StakesWentUp};

use super::before_go;
use super::changes::ChangedFiles;
use super::read_prompt::is_high_stakes;
use super::record::{RunArm, TaskRun};
use crate::daemon::Daemon;
use crate::{repo_settings, tasks};

const HIGH_STAKES: &str = "high_stakes";

pub async fn your_paths(daemon: &Arc<Daemon>, repos: Vec<RepoId>) -> Result<Vec<String>, RpcError> {
    let home = daemon.config().home.clone();
    let of_repo = move |repo: RepoId| {
        let settings = repo_settings::read(&home, &repo)
            .inspect_err(|error| tracing::warn!(?error, "can't read a repo's high-stakes paths"));
        settings.map_or_else(|_| Vec::new(), |(_, values)| paths_in(&values))
    };
    let read = move || repos.into_iter().flat_map(of_repo).collect();
    tokio::task::spawn_blocking(read)
        .await
        .map_err(|error| RpcError::internal(error.to_string()))
}

fn paths_in(settings: &Value) -> Vec<String> {
    let listed = settings[HIGH_STAKES].as_array().into_iter().flatten();
    listed
        .filter_map(Value::as_str)
        .map(str::to_string)
        .collect()
}

pub async fn go_up_with(daemon: &Arc<Daemon>, run: &TaskRun, changed: &ChangedFiles) -> TaskRun {
    if run.for_task.found.stakes == Stakes::High {
        return run.clone();
    }
    let Some((_, path)) = first_high_stakes_file(daemon, changed).await else {
        return run.clone();
    };
    daemon.change_run(&run.session, |run| run.for_task.found.stakes = Stakes::High);
    let names_it = |arm: &&RunArm| {
        let handoff = arm.handoff.as_ref();
        handoff.is_some_and(|own| own.files.iter().any(|file| file.contains(&path)))
    };
    let by = run.arms.iter().rev().find(names_it).or(run.arms.last());
    if let Some(arm) = by {
        let why = StakesWentUp {
            name: arm.shown_name.clone(),
            path: path.clone(),
        };
        tasks::stakes_went_up(daemon, &run.session, &run.task, why)
            .inspect_err(|error| tracing::warn!(error = error.message, "can't show the stakes"))
            .ok();
    }
    let run = daemon
        .runs()
        .get(&run.session)
        .unwrap_or_else(|| run.clone());
    before_go::show_arms(daemon, &run)
        .await
        .inspect_err(|error| tracing::warn!(error = error.message, "can't show who plays"))
        .ok();
    run
}

pub async fn first_high_stakes_file(
    daemon: &Arc<Daemon>,
    changed: &ChangedFiles,
) -> Option<(RepoId, String)> {
    for (repo, files) in changed.iter().filter(|(_, files)| !files.is_empty()) {
        let yours = your_paths(daemon, vec![repo.clone()]).await;
        let yours = yours.unwrap_or_default();
        if let Some(path) = files.iter().find(|path| is_high_stakes(path, &yours)) {
            return Some((repo.clone(), path.clone()));
        }
    }
    None
}
