use std::path::Path;
use std::sync::Arc;

use tako_protocol::learning_session::WhySuggested;
use tako_protocol::note::NoteId;
use tako_protocol::retro::Retro;
use tako_protocol::storage::RepoId;
use tako_protocol::types::SessionId;

use super::{CLOSE, goes_on, is_in};
use crate::daemon::Daemon;
use crate::learner::unclear::Unclear;
use crate::loops::record::TaskRun;
use crate::notes::id;
use crate::{tasks, timestamp};

pub fn asks_when_it_is_time(daemon: &Daemon, session: &SessionId) {
    let starts = daemon.change_run(session, |run| {
        let is_here = is_in(run, CLOSE);
        let own = run.learns.as_mut().filter(|_| is_here)?;
        let is_new = !std::mem::replace(&mut own.is_closing, true);
        is_new.then(|| run.clone())
    });
    let Some(run) = starts.flatten() else {
        return;
    };
    is_clear_now(daemon, &run);
    let asked = tasks::change_retro(daemon, session, &run.task, |retro| {
        *retro = Some(Retro::Open);
        Ok(())
    });
    if let Err(error) = asked {
        tracing::warn!(error = error.message, "can't ask what is still unclear");
    }
}

pub fn is_clear_now(daemon: &Daemon, run: &TaskRun) {
    let why = run.learns.as_ref().and_then(|own| own.why.as_ref());
    let Some(WhySuggested::StillUnclear { note, .. }) = why else {
        return;
    };
    if let Err(error) = daemon.learner().is_clear_now(note) {
        tracing::warn!(%error, "can't forget what was unclear");
    }
}

pub fn is_said(daemon: &Daemon, run: &TaskRun, line: &str) {
    daemon.change_run(&run.session, |newest| {
        if let Some(own) = newest.learns.as_mut().filter(|_| newest.task == run.task) {
            own.still_unclear = Some(line.to_string());
        }
    });
}

pub fn is_saved(daemon: &Daemon, run: &TaskRun, note: &Path, repo: Option<RepoId>) {
    let Some(own) = &run.learns else {
        return;
    };
    let line = Unclear {
        note: note_id(daemon, note),
        files: if repo == own.topic.repo {
            own.topic.files.clone()
        } else {
            Vec::new()
        },
        repo,
        concepts: own.topic.concepts.clone(),
        at: timestamp::now_in_seconds(),
    };
    if let Err(error) = daemon.learner().is_unclear(line) {
        tracing::warn!(%error, "can't keep what is still unclear for the next session");
    }
}

fn note_id(daemon: &Daemon, note: &Path) -> NoteId {
    let in_home = note.strip_prefix(&daemon.config().home).unwrap_or(note);
    id::of(&in_home.to_string_lossy())
}

pub fn is_over(daemon: &Arc<Daemon>, run: &TaskRun) {
    goes_on(daemon, run, CLOSE);
}
