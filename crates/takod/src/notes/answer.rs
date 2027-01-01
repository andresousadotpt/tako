use std::path::PathBuf;

use tako_protocol::RpcError;
use tako_protocol::note::{NoteSaveAnswerParams, WrittenBy};
use tako_redact::redact;
use time::OffsetDateTime;

use super::{NewNote, save};
use crate::daemon::Daemon;
use crate::loops::runner::last_message;

const NO_ANSWER: &str = "There's no answer to save yet.";

pub fn save_the_last(daemon: &Daemon, params: &NoteSaveAnswerParams) -> Result<PathBuf, RpcError> {
    let NoteSaveAnswerParams { session, arm } = params;
    let file = daemon.session_file(session)?;
    let record = file
        .arm(arm)
        .ok_or_else(|| RpcError::not_found("arm", &arm.0))?;
    let said = last_message(&daemon.arms().history(arm).unwrap_or_default());
    let text = redact(&said, &daemon.secret_values());
    if text.trim().is_empty() {
        return Err(RpcError::invalid_request(NO_ANSWER));
    }
    let run = daemon.runs().get(session);
    let shown_name = run.as_ref().and_then(|run| run.shown_name_of(arm));
    let repo = daemon.repo_that_stays(session, &record.repo);
    let note = NewNote {
        by: WrittenBy::Tako,
        name: Some(shown_name.unwrap_or(&arm.0)),
        repo: repo.as_ref(),
        session: Some(session),
        text: &text,
    };
    save(&daemon.config().home, &note, OffsetDateTime::now_utc())
        .map_err(|error| RpcError::internal(error.to_string()))
}
