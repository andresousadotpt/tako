use std::sync::Arc;

use jiff::SignedDuration;
use tako_protocol::schedule::RunCause;

use super::found::{self, Found};
use super::run;
use crate::daemon::Daemon;
use crate::timer::{self, Due, Kind, next_due};

pub fn start(daemon: &Arc<Daemon>) {
    let look_now = Arc::clone(&daemon.schedules().look_now);
    timer::keep_looking(daemon, look_now, look);
}

async fn look(daemon: Arc<Daemon>) -> Option<SignedDuration> {
    let schedules = found::all(&daemon).await.schedules;
    let watched = found::watched(&schedules);
    let now = daemon.config().clock.now();
    let due = daemon.timer().tick(Kind::Schedules, &watched, &now);
    for due in due {
        start_due(&daemon, &schedules, due).await;
    }
    next_due(&watched, &daemon.config().clock.now())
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
