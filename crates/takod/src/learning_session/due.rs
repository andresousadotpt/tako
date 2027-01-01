use std::sync::Arc;

use jiff::Timestamp;
use jiff::tz::TimeZone;
use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::explain::ExplainState;
use tako_protocol::learning_session::{DueItem, TaskDueParams, Topic};
use tako_protocol::types::{Empty, SessionId};

use super::{DUE, goes_on, is_in};
use crate::daemon::Daemon;
use crate::loops::record::TaskRun;
use crate::loops::runner;
use crate::params::field;
use crate::practice::{Code, Drills, ForASession, Now, Waiting, shown};

const MOST_TOO_HARD: usize = 2;
const MOST_FROM_OTHER_AREAS: usize = 3;
const NOT_NOW: &str = "No item waits for you here.";

pub fn picks_when_it_is_time(daemon: &Arc<Daemon>, session: &SessionId) {
    let starts = daemon.change_run(session, |run| {
        let is_here = is_still_to_come(run);
        let own = run.learns.as_mut().filter(|_| is_here)?;
        let is_new = !std::mem::replace(&mut own.looks_for_items, true);
        is_new.then(|| run.clone())
    });
    if let Some(run) = starts.flatten() {
        tokio::spawn(picks(Arc::clone(daemon), run));
    }
}

pub fn is_still_to_come(run: &TaskRun) -> bool {
    let own = run.learns.as_ref();
    is_in(run, DUE) && own.is_some_and(|own| own.due.is_none())
}

async fn picks(daemon: Arc<Daemon>, run: TaskRun) {
    let Some(own) = &run.learns else {
        return;
    };
    let items = items_about(&daemon, own.topic.clone()).await;
    let has_none = items.is_empty();
    daemon.change_run(&run.session, |newest| {
        if let Some(own) = newest.learns.as_mut().filter(|_| newest.task == run.task) {
            own.due = Some(items);
        }
    });
    if has_none && !shows_that_you_were_right(&daemon, &run) {
        goes_on(&daemon, &run, DUE);
    }
}

fn shows_that_you_were_right(daemon: &Daemon, run: &TaskRun) -> bool {
    let explain = daemon.task(&run.session).and_then(|task| task.explain);
    explain.is_some_and(|explain| matches!(explain.state, ExplainState::Right { .. }))
}

async fn items_about(daemon: &Arc<Daemon>, topic: Topic) -> Vec<DueItem> {
    let zone = TimeZone::system();
    let now = Now {
        at: Timestamp::now(),
        zone: &zone,
        drills: Drills::Off,
    };
    let found = daemon.practice().for_a_session(&now, &topic);
    let found = found.inspect_err(|error| tracing::warn!(%error, "can't read the due items"));
    let Ok(ForASession {
        too_hard,
        from_other_areas,
        left_today,
    }) = found
    else {
        return Vec::new();
    };
    let too_hard = still_there(daemon, too_hard, MOST_TOO_HARD.min(left_today)).await;
    let most = MOST_FROM_OTHER_AREAS.min(left_today - too_hard.len());
    let others = still_there(daemon, from_other_areas, most).await;
    let as_shown = |was_too_hard| {
        move |own: Waiting| DueItem {
            item: shown(&own, &now),
            was_too_hard,
        }
    };
    let too_hard = too_hard.into_iter().map(as_shown(true));
    too_hard
        .chain(others.into_iter().map(as_shown(false)))
        .collect()
}

async fn still_there(daemon: &Daemon, items: Vec<Waiting>, most: usize) -> Vec<Waiting> {
    let mut found = Vec::new();
    for own in items {
        if found.len() == most {
            break;
        }
        let is_about_code = own.item.head.source.lines().is_some();
        let code = Code::of(daemon, own.repo.as_ref(), &own.item).await;
        let is_the_same = |code: Code| code.lines().is_some() && code.what_changed().is_none();
        if !is_about_code || code.is_some_and(is_the_same) {
            found.push(own);
        }
    }
    found
}

pub async fn answer(daemon: Arc<Daemon>, params: Option<Value>) -> Result<Empty, RpcError> {
    let params = TaskDueParams {
        session: field(params.as_ref(), "session")?,
        task: field(params.as_ref(), "task")?,
    };
    let run = daemon.runs().get(&params.session);
    let waits = |run: &TaskRun| {
        let own = run.learns.as_ref();
        run.task == params.task && is_in(run, DUE) && own.is_some_and(|own| own.due.is_some())
    };
    if !run.is_some_and(|run| waits(&run)) {
        return Err(RpcError::invalid_request(NOT_NOW));
    }
    runner::goes_on_after_your_part(&daemon, &params.session).await?;
    Ok(Empty {})
}
