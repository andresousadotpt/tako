use std::sync::Arc;

use jiff::SignedDuration;
use tako_protocol::bot::StartedBy;

use super::found::{self, Found};
use super::{changed, heartbeat, run, webhooks};
use crate::daemon::Daemon;
use crate::definitions::bot::Trigger;
use crate::timer::{self, Kind, Watched, key_of, next_due};

const TOO_OFTEN: &str = "It started 12 times in an hour, so tako paused it. Look at its last runs, then start it again.";

pub fn start(daemon: &Arc<Daemon>) {
    let look_now = Arc::clone(&daemon.bots().look_now);
    timer::keep_looking(daemon, look_now, look);
}

async fn look(daemon: Arc<Daemon>) -> Option<SignedDuration> {
    let bots = found::all(&daemon).await.bots;
    let watched: Vec<Watched> = bots.iter().map(watched).collect();
    let before = daemon.timer().in_line();
    put_the_due_ones_in_line(&daemon, &watched);
    start_those_with_room(&daemon, &bots).await;
    heartbeat::forget_those_of_no_bot(&daemon, &bots).await;
    webhooks::keep_listening(&daemon, &bots).await;
    let next_look = heartbeat::look_where_due(&daemon, &bots);
    if daemon.timer().in_line() != before {
        changed(&daemon);
    }
    let next_time = next_due(&watched, &daemon.config().clock.now());
    next_time.into_iter().chain(next_look).min()
}

fn put_the_due_ones_in_line(daemon: &Daemon, watched: &[Watched]) {
    let now = daemon.config().clock.now();
    let mut timer = daemon.timer();
    for due in timer.tick(Kind::Bots, watched, &now) {
        let started_by = StartedBy::Timer {
            due: due.at.to_string(),
            late: due.late,
        };
        timer.put_in_line(&due.key, started_by, now.timestamp());
    }
}

async fn start_those_with_room(daemon: &Arc<Daemon>, bots: &[Found]) {
    let waiting = daemon.timer().in_line();
    for key in waiting {
        let bot = bots.iter().find(|bot| key_of_bot(bot) == key);
        if let Some(bot) = bot.filter(|bot| bot.on) {
            if daemon.room_for(&bot.id).is_ok() {
                start_next_run(daemon, bot, &key).await;
            }
        } else {
            daemon.timer().leave_line(&key);
        }
    }
}

async fn start_next_run(daemon: &Arc<Daemon>, bot: &Found, key: &str) {
    let Some(started_by) = daemon.timer().leave_line(key) else {
        return;
    };
    let now = daemon.config().clock.now().timestamp();
    if comes_from_outside(&started_by) && !daemon.timer().may_start_again(key, now) {
        daemon.timer().pause(key, TOO_OFTEN.to_string());
        return;
    }
    let started = run::start_from_the_line(daemon, bot, started_by.clone()).await;
    if let Err(error) = started {
        tracing::warn!(bot = %key, error = %error.message, "a bot can't start yet");
        let now = daemon.config().clock.now().timestamp();
        daemon.timer().put_in_line(key, started_by, now);
    }
}

fn comes_from_outside(started_by: &StartedBy) -> bool {
    !matches!(
        started_by,
        StartedBy::You | StartedBy::Message { .. } | StartedBy::Timer { .. }
    )
}

fn watched(found: &Found) -> Watched {
    let bot = found.read.as_ref().ok().filter(|_| found.on);
    let runs_at = bot.and_then(|bot| match &bot.trigger {
        Trigger::Cron(cron) => Some(cron.as_ref().clone()),
        _ => None,
    });
    Watched {
        key: key_of_bot(found),
        runs_at,
    }
}

pub fn key_of_bot(found: &Found) -> String {
    key_of(found.id.repo.as_ref(), &found.id.name)
}
