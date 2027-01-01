use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::learning_session::{
    LearningDismissParams, LearningSuggestParams, LearningSuggestResult,
};
use tako_protocol::types::{Empty, SessionId};
use time::OffsetDateTime;

use crate::daemon::Daemon;
use crate::error::without_code;
use crate::learning_session::{Pick, Place};
use crate::loops::cast::folders_of;
use crate::params::field;
use crate::scratch;
use crate::session_methods::identify_folders_of;
use crate::sessions::file::SessionFile;

pub async fn suggest(
    daemon: Arc<Daemon>,
    params: Option<Value>,
) -> Result<LearningSuggestResult, RpcError> {
    let params = LearningSuggestParams {
        session: field(params.as_ref(), "session")?,
        path: field(params.as_ref(), "path")?,
    };
    let file = daemon.session_file(&params.session)?;
    let places = places_of(&daemon, &file).await?;
    if places.is_empty() && has_a_folder_of_yours(&daemon, &file) {
        return Ok(LearningSuggestResult::default());
    }
    let rows = tokio::task::spawn_blocking(move || {
        Pick {
            home: &daemon.config().home,
            learner: daemon.learner(),
            git: daemon.git_without_your_path(),
            places: &places,
            inside: params.path.as_deref(),
            sessions: &daemon.sessions_made_at(),
            titles: &titles(&daemon),
            now: OffsetDateTime::now_utc(),
        }
        .rows()
    });
    let rows = rows
        .await
        .map_err(|error| RpcError::internal(error.to_string()))?;
    Ok(LearningSuggestResult { rows })
}

pub fn dismiss(daemon: &Daemon, params: Option<&Value>) -> Result<Empty, RpcError> {
    let params = LearningDismissParams {
        note: field(params, "note")?,
    };
    daemon
        .learner()
        .is_clear_now(&params.note)
        .map_err(|error| RpcError::internal(without_code(&error)))?;
    Ok(Empty {})
}

async fn places_of(daemon: &Daemon, file: &SessionFile) -> Result<Vec<Place>, RpcError> {
    let scratch = scratch::own_folder(&daemon.config().home, file);
    let identified = identify_folders_of(daemon, file).await?;
    let folders = folders_of(&identified, None).into_iter();
    let yours = folders.filter(|(folder, _)| Some(folder) != scratch.as_ref());
    Ok(yours
        .map(|(folder, repo)| Place {
            is_plain: identified.is_plain(&folder),
            repo,
            folder,
        })
        .collect())
}

fn has_a_folder_of_yours(daemon: &Daemon, file: &SessionFile) -> bool {
    let scratch = scratch::own_folder(&daemon.config().home, file);
    let mut folders = file.folders.iter();
    folders.any(|folder| Some(folder) != scratch.as_ref())
}

fn titles(daemon: &Daemon) -> BTreeMap<SessionId, String> {
    let titles = daemon.session_titles().into_iter();
    titles
        .filter_map(|(session, title)| {
            let given = title.given.map(|given| given.text);
            Some((session, title.yours.or(given)?))
        })
        .collect()
}
