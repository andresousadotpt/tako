use std::sync::Arc;

use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::note::WrittenBy;
use tako_protocol::retro::{Retro, RetroReply, TaskRetroParams};
use tako_protocol::task::TaskCloseCompareParams;
use tako_protocol::types::Empty;
use tako_redact::redact;
use time::OffsetDateTime;

use super::keep;
use crate::daemon::Daemon;
use crate::notes::{self, NewNote};
use crate::params::field;
use crate::{learning_session, tasks};

const RETRO: &str = "retro";
const OFF: &str = "off";
const NOT_OPEN: &str = "This question is closed.";
const NO_LINE: &str = "Write one line, or press Esc.";

pub fn close_compare(daemon: &Daemon, params: Option<&Value>) -> Result<Empty, RpcError> {
    let TaskCloseCompareParams {
        session,
        task,
        compare,
    } = TaskCloseCompareParams {
        session: field(params, "session")?,
        task: field(params, "task")?,
        compare: field(params, "compare")?,
    };
    let asks = is_on(&daemon.settings().values).then_some(Retro::Open);
    tasks::close_compare(daemon, &session, &task, &compare, asks)?;
    Ok(Empty {})
}

pub fn asks_after_a_session(daemon: &Daemon) -> bool {
    is_on(&daemon.settings().values)
}

fn is_on(settings: &Value) -> bool {
    match settings.get(RETRO) {
        Some(Value::Bool(is_on)) => *is_on,
        Some(value) => value.as_str() != Some(OFF),
        None => true,
    }
}

pub fn answer(daemon: &Arc<Daemon>, params: Option<&Value>) -> Result<Empty, RpcError> {
    let params = TaskRetroParams {
        session: field(params, "session")?,
        task: field(params, "task")?,
        reply: field(params, "reply")?,
    };
    let your_line = match &params.reply {
        RetroReply::Skip => None,
        RetroReply::Save { text } => Some(one_line(daemon, text)?),
    };
    let repos = daemon.session_file(&params.session)?.repos;
    let mut repos = repos.iter();
    let repo = repos.find_map(|own| daemon.repo_that_stays(&params.session, &own.repo));
    let home = &daemon.config().home;
    let run = daemon.runs().get(&params.session);
    let run = run.filter(|run| run.task == params.task);
    let learns = run.as_ref().and_then(|run| run.learns.as_ref());
    let repo = match learns {
        Some(own) => own
            .topic
            .repo
            .as_ref()
            .and_then(|own| daemon.repo_that_stays(&params.session, own)),
        None => repo,
    };
    let mut saved_in = None;
    tasks::change_retro(daemon, &params.session, &params.task, |retro| {
        if *retro != Some(Retro::Open) {
            return Err(RpcError::invalid_request(NOT_OPEN));
        }
        let Some(text) = &your_line else {
            *retro = Some(Retro::Over);
            return Ok(());
        };
        let note = NewNote {
            by: WrittenBy::You,
            name: None,
            repo: repo.as_ref(),
            session: Some(&params.session),
            text,
        };
        let saved = notes::save(home, &note, OffsetDateTime::now_utc());
        saved_in = Some(saved.map_err(|error| RpcError::internal(error.to_string()))?);
        *retro = Some(Retro::Saved);
        Ok(())
    })?;
    let Some(run) = run else {
        return Ok(Empty {});
    };
    if let Some(note) = &saved_in {
        learning_session::line_is_saved(daemon, &run, note, repo);
    }
    if let Some(line) = &your_line {
        learning_session::line_is_said(daemon, &run, line);
        keep::wrote_a_note(daemon, &run, line);
    }
    learning_session::is_closed(daemon, &run);
    Ok(Empty {})
}

fn one_line(daemon: &Daemon, text: &str) -> Result<String, RpcError> {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.is_empty() {
        return Err(RpcError::invalid_request(NO_LINE));
    }
    Ok(redact(&line, &daemon.secret_values()))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn it_asks_unless_you_turned_it_off() {
        assert!(is_on(&json!({})));
        assert!(is_on(&json!({"retro": "on"})));
        assert!(is_on(&json!({"retro": null})));
        assert!(!is_on(&json!({"retro": "off"})));
        assert!(!is_on(&json!({"retro": false})));
    }
}
