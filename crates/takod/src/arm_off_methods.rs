use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{Value, json};
use tako_protocol::RpcError;
use tako_protocol::arm_file::{ArmIsOff, ArmOffPlace};
use tako_protocol::storage::RepoId;
use tako_protocol::types::{Empty, SessionId};

use crate::arm_file_methods;
use crate::daemon::Daemon;
use crate::definitions::name;
use crate::loops::before_go;
use crate::params::field;
use crate::storage::set_error;
use crate::{folder_id, repo_settings};

const ARMS_OFF: &str = "arms_off";

pub async fn set_off(daemon: Arc<Daemon>, params: Option<Value>) -> Result<Empty, RpcError> {
    let arm: String = field(params.as_ref(), "name")?;
    let is_off: bool = field(params.as_ref(), "is_off")?;
    let place: ArmOffPlace = field(params.as_ref(), "place")?;
    name::check(&arm).map_err(|_| RpcError::invalid_params("name"))?;
    match place {
        ArmOffPlace::Session { session } => {
            daemon.change_session_if_written(&session, |file| {
                file.arms_off = with(&file.arms_off, &arm, is_off);
            })?;
        }
        ArmOffPlace::Repo { folder } => set_off_in(&daemon, folder, arm, is_off).await?,
        ArmOffPlace::You => daemon.change_setting(vec![ARMS_OFF.to_string()], |names| {
            json!(with(&names_in(names), &arm, is_off))
        })?,
    }
    arm_file_methods::notify_changed(&daemon);
    before_go::show_which_arms_are_off(&daemon).await;
    Ok(Empty {})
}

async fn set_off_in(
    daemon: &Arc<Daemon>,
    folder: PathBuf,
    arm: String,
    is_off: bool,
) -> Result<(), RpcError> {
    let daemon = Arc::clone(daemon);
    tokio::task::spawn_blocking(move || {
        let repo = repo_of(&daemon, &folder).ok_or_else(|| RpcError::bad_folder(&folder))?;
        let home = &daemon.config().home;
        let key = vec![ARMS_OFF.to_string()];
        let (_, values) = repo_settings::read(home, &repo).map_err(RpcError::settings_broken)?;
        let names = json!(with(&names_in(&values[ARMS_OFF]), &arm, is_off));
        repo_settings::write(home, &repo, &[(key.clone(), names)])
            .map_err(|error| set_error(key, error))
    })
    .await
    .map_err(|error| RpcError::internal(error.to_string()))?
}

pub async fn arms_off(
    daemon: &Arc<Daemon>,
    session: Option<&SessionId>,
    folders: Vec<PathBuf>,
) -> Result<Vec<ArmIsOff>, RpcError> {
    let in_a_session = session.and_then(|session| daemon.session_file(session).ok());
    let mut off = in_a_session
        .map(|file| {
            let session = file.session.clone();
            at(ArmOffPlace::Session { session }, file.arms_off)
        })
        .unwrap_or_default();
    let daemon = Arc::clone(daemon);
    let elsewhere = tokio::task::spawn_blocking(move || {
        let in_repos = folders.into_iter().flat_map(|folder| {
            let names = off_in(&daemon, &folder);
            at(ArmOffPlace::Repo { folder }, names)
        });
        let everywhere = names_in(&daemon.settings().values[ARMS_OFF]);
        in_repos
            .chain(at(ArmOffPlace::You, everywhere))
            .collect::<Vec<ArmIsOff>>()
    })
    .await
    .map_err(|error| RpcError::internal(error.to_string()))?;
    off.extend(elsewhere);
    Ok(off)
}

fn off_in(daemon: &Daemon, folder: &Path) -> Vec<String> {
    let Some(repo) = repo_of(daemon, folder) else {
        return Vec::new();
    };
    match repo_settings::read(&daemon.config().home, &repo) {
        Ok((_, values)) => names_in(&values[ARMS_OFF]),
        Err(error) => {
            tracing::warn!(?error, "can't read which arms are off in a repo");
            Vec::new()
        }
    }
}

fn repo_of(daemon: &Daemon, folder: &Path) -> Option<RepoId> {
    let config = daemon.config();
    folder_id::repo_or_folder(&config.git, &config.home, folder)
}

fn at(place: ArmOffPlace, names: Vec<String>) -> Vec<ArmIsOff> {
    let off = |name| ArmIsOff {
        name,
        place: place.clone(),
    };
    names.into_iter().map(off).collect()
}

fn names_in(list: &Value) -> Vec<String> {
    let names = list.as_array().into_iter().flatten();
    names
        .filter_map(Value::as_str)
        .map(str::to_string)
        .collect()
}

fn with(names: &[String], arm: &str, is_off: bool) -> Vec<String> {
    let others = names.iter().filter(|name| *name != arm).cloned();
    others.chain(is_off.then(|| arm.to_string())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_arm_is_in_the_list_once_while_it_is_off() {
        let names = vec!["skeptic".to_string(), "tester".to_string()];
        assert_eq!(with(&names, "skeptic", true), ["tester", "skeptic"]);
        assert_eq!(with(&names, "skeptic", false), ["tester"]);
        assert_eq!(with(&names, "coach", false), names);
    }

    #[test]
    fn reads_only_names_from_a_list_you_wrote_by_hand() {
        assert_eq!(names_in(&json!(["skeptic", 3])), ["skeptic"]);
        assert!(names_in(&json!("skeptic")).is_empty());
        assert!(names_in(&Value::Null).is_empty());
    }
}
