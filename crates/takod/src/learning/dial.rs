use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::storage::RepoId;

use crate::daemon::Daemon;
use crate::repo_settings;

const LEARNING_DIAL: &str = "learning_dial";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LearningDial {
    Ship,
    #[default]
    Balanced,
    Learn,
}

pub async fn dial_of(daemon: &Arc<Daemon>, repos: &[RepoId]) -> Result<LearningDial, RpcError> {
    let yours = dial_in(&daemon.settings().values).unwrap_or_default();
    let home = daemon.config().home.clone();
    let repos = repos.to_vec();
    let read = move || {
        let of_repo = |repo: RepoId| {
            let settings = repo_settings::read(&home, &repo)
                .inspect_err(|error| tracing::warn!(?error, "can't read a repo's learning dial"));
            let own = settings.ok().and_then(|(_, values)| dial_in(&values));
            own.unwrap_or(yours)
        };
        repos.into_iter().map(of_repo).max()
    };
    let most = tokio::task::spawn_blocking(read)
        .await
        .map_err(|error| RpcError::internal(error.to_string()))?;
    Ok(most.unwrap_or(yours))
}

fn dial_in(settings: &Value) -> Option<LearningDial> {
    let value = settings.get(LEARNING_DIAL).filter(|own| !own.is_null())?;
    serde_json::from_value(value.clone())
        .inspect_err(|_| tracing::warn!(%value, "learning_dial must be learn, balanced, or ship"))
        .ok()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_dial_that_isnt_there_or_isnt_known_is_none() {
        assert_eq!(
            dial_in(&json!({"learning_dial": "learn"})),
            Some(LearningDial::Learn)
        );
        assert_eq!(dial_in(&json!({"learning_dial": "deep"})), None);
        assert_eq!(dial_in(&json!({})), None);
    }

    #[test]
    fn the_dial_that_teaches_more_is_the_highest() {
        let dials = [
            LearningDial::Ship,
            LearningDial::Learn,
            LearningDial::Balanced,
        ];
        assert_eq!(dials.into_iter().max(), Some(LearningDial::Learn));
    }
}
