use std::sync::{Arc, Weak};
use std::time::Duration;

use tako_protocol::schedule::RunCause;
use tokio::time::timeout;

use super::found::{self, Found};
use super::run;
use crate::daemon::Daemon;
use crate::timer::{Due, Kind, next_due};

pub fn start(daemon: &Arc<Daemon>) {
    let weak = Arc::downgrade(daemon);
    let look_now = Arc::clone(&daemon.schedules().look_now);
    tokio::spawn(async move {
        while let Some(wait) = look(&weak).await {
            let _ = timeout(wait, look_now.notified()).await;
        }
    });
}

async fn look(daemon: &Weak<Daemon>) -> Option<Duration> {
    let daemon = daemon.upgrade()?;
    let gap = daemon.config().look_at_the_clock_every;
    if daemon.is_stopping() {
        return None;
    }
    if daemon.refuse_new_work().is_err() {
        return Some(gap);
    }
    let schedules = found::all(&daemon).await.schedules;
    let watched = found::watched(&schedules);
    let now = daemon.config().clock.now();
    let due = daemon.timer().tick(Kind::Schedules, &watched, &now);
    for due in due {
        start_due(&daemon, &schedules, due).await;
    }
    let until_the_next = next_due(&watched, &daemon.config().clock.now())
        .and_then(|wait| Duration::try_from(wait).ok());
    Some(until_the_next.map_or(gap, |wait| wait.min(gap)))
}

async fn start_due(daemon: &Arc<Daemon>, schedules: &[Found], due: Due) {
    let is_due = |found: &&Found| found::key_of(&found.id) == due.key;
    let Some(found) = schedules.iter().find(is_due) else {
        return;
    };
    let cause = RunCause::Timer {
        due: due.at.to_string(),
        late: due.late,
    };
    if let Err(error) = run::start_or_skip(daemon, found, cause).await {
        tracing::warn!(schedule = %due.key, error = %error.message, "a schedule can't run");
    }
}
