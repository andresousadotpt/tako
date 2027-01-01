mod command;
mod pull_requests;

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use jiff::{SignedDuration, Timestamp};
use tako_protocol::bot::{CantCheck, StartedBy};

use super::changed;
use super::found::Found;
use super::line::key_of_bot;
use crate::daemon::Daemon;
use crate::definitions::bot::{Bot, Heartbeat, Trigger, Watches};

const MOST_FAILURES: u32 = 3;
const FAILED_TOO_OFTEN: &str =
    "Its heartbeat failed 3 times in a row, so tako paused it. Fix it, then start the bot again.";

#[derive(Default)]
pub struct Heartbeats(Mutex<HashMap<String, Beat>>);

#[derive(Debug, Default)]
struct Beat {
    began: Option<Timestamp>,
    looks_now: bool,
    last_good: Option<Timestamp>,
    cant: Option<String>,
    failures: u32,
}

impl Heartbeats {
    pub fn cant_check(&self, key: &str) -> Option<CantCheck> {
        let beats = self.beats();
        let beat = beats.get(key)?;
        Some(CantCheck {
            why: beat.cant.clone()?,
            last: beat.last_good.map(|last| last.to_string()),
        })
    }

    fn begins(&self, key: &str, every: SignedDuration, now: Timestamp) -> bool {
        let mut beats = self.beats();
        let beat = beats.entry(key.to_string()).or_default();
        let is_due = beat.next(every).is_none_or(|next| next <= now) && !beat.looks_now;
        if is_due {
            beat.began = Some(now);
            beat.looks_now = true;
        }
        is_due
    }

    fn ends(&self, key: &str, cant: Option<String>, now: Timestamp) -> bool {
        let mut beats = self.beats();
        let beat = beats.entry(key.to_string()).or_default();
        beat.looks_now = false;
        if cant.is_none() {
            beat.last_good = Some(now);
            beat.failures = 0;
        } else {
            beat.failures += 1;
        }
        let is_news = beat.cant != cant;
        beat.cant = cant;
        is_news
    }

    fn failed_too_often(&self, key: &str) -> bool {
        let mut beats = self.beats();
        let Some(beat) = beats.get_mut(key) else {
            return false;
        };
        let is_too_often = beat.failures >= MOST_FAILURES;
        if is_too_often {
            beat.failures = 0;
            beat.cant = None;
        }
        is_too_often
    }

    fn next(&self, key: &str, every: SignedDuration) -> Option<Timestamp> {
        self.beats().get(key)?.next(every)
    }

    fn beats(&self) -> MutexGuard<'_, HashMap<String, Beat>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Beat {
    fn next(&self, every: SignedDuration) -> Option<Timestamp> {
        self.began?.checked_add(every).ok()
    }
}

pub fn look_where_due(daemon: &Arc<Daemon>, bots: &[Found]) -> Option<SignedDuration> {
    let heartbeats = &daemon.bots().heartbeats;
    let mut next = None;
    for found in bots {
        let key = key_of_bot(found);
        let Some((bot, heartbeat)) = heartbeat_of(found) else {
            continue;
        };
        if daemon.timer().paused(&key).is_some() {
            continue;
        }
        let every = signed(heartbeat.every);
        let now = daemon.config().clock.now().timestamp();
        if heartbeats.begins(&key, every, now) {
            let (daemon, found) = (Arc::clone(daemon), found.clone());
            let bot = bot.clone();
            tokio::spawn(async move { look(&daemon, &found, &bot).await });
        }
        let until = heartbeats
            .next(&key, every)
            .map(|next| next.duration_since(now));
        next = next.into_iter().chain(until).min();
    }
    next
}

pub async fn forget_those_of_no_bot(daemon: &Arc<Daemon>, bots: &[Found]) {
    let run_a_command = bots.iter().filter(|found| {
        heartbeat_of(found)
            .is_some_and(|(_, heartbeat)| matches!(heartbeat.watches, Watches::Command(_)))
    });
    let keys: HashSet<String> = run_a_command.map(key_of_bot).collect();
    command::remove_those_of_no_bot(daemon, keys).await;
}

fn heartbeat_of(found: &Found) -> Option<(&Bot, &Heartbeat)> {
    let bot = found.read.as_ref().ok().filter(|_| found.on)?;
    match &bot.trigger {
        Trigger::Heartbeat(heartbeat) => Some((bot, heartbeat)),
        _ => None,
    }
}

fn signed(every: Duration) -> SignedDuration {
    SignedDuration::try_from(every).unwrap_or(SignedDuration::MAX)
}

async fn look(daemon: &Arc<Daemon>, found: &Found, bot: &Bot) {
    let key = key_of_bot(found);
    let Trigger::Heartbeat(heartbeat) = &bot.trigger else {
        return;
    };
    let seen = match &heartbeat.watches {
        Watches::YourPullRequests => pull_requests::look(daemon, found, bot, &key).await,
        Watches::Command(command) => command::look(daemon, found, bot, (&key, command)).await,
    };
    let now = daemon.config().clock.now().timestamp();
    let (started_by, cant): (Option<StartedBy>, _) = match seen {
        Ok(started_by) => (started_by, None),
        Err(why) => (None, Some(why)),
    };
    let heartbeats = &daemon.bots().heartbeats;
    let is_news = heartbeats.ends(&key, cant.clone(), now) || started_by.is_some();
    let runs_a_command = matches!(heartbeat.watches, Watches::Command(_));
    if let Some(why) = cant.filter(|_| runs_a_command && heartbeats.failed_too_often(&key)) {
        let why = format!("{FAILED_TOO_OFTEN} {why}");
        daemon.timer().pause(&key, why);
        changed(daemon);
        return;
    }
    if let Some(started_by) = started_by {
        daemon.timer().put_in_line(&key, started_by, now);
    }
    if is_news {
        changed(daemon);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "pr-watcher";
    const MINUTE: SignedDuration = SignedDuration::from_mins(1);

    fn at(seconds: i64) -> Timestamp {
        Timestamp::from_second(1_800_000_000 + seconds).unwrap()
    }

    #[test]
    fn one_look_at_a_time_and_no_sooner_than_every() {
        let heartbeats = Heartbeats::default();
        assert!(heartbeats.begins(KEY, MINUTE, at(0)));
        assert!(!heartbeats.begins(KEY, MINUTE, at(90)));
        heartbeats.ends(KEY, None, at(90));
        assert!(heartbeats.begins(KEY, MINUTE, at(91)));
        heartbeats.ends(KEY, None, at(92));
        assert!(!heartbeats.begins(KEY, MINUTE, at(150)));
        assert_eq!(heartbeats.next(KEY, MINUTE), Some(at(151)));
    }

    #[test]
    fn a_failed_look_says_why_and_when_it_last_worked() {
        let heartbeats = Heartbeats::default();
        let offline = || Some("offline".to_string());
        assert!(!heartbeats.ends(KEY, None, at(0)));
        assert_eq!(heartbeats.cant_check(KEY), None);
        assert!(heartbeats.ends(KEY, offline(), at(60)));
        assert!(!heartbeats.ends(KEY, offline(), at(120)));
        let cant = heartbeats.cant_check(KEY).unwrap();
        assert_eq!(cant.why, "offline");
        assert_eq!(cant.last, Some(at(0).to_string()));
        assert!(heartbeats.ends(KEY, None, at(180)));
    }

    #[test]
    fn three_failures_in_a_row_are_too_many() {
        let heartbeats = Heartbeats::default();
        let fails = || heartbeats.ends(KEY, Some("exit 1".to_string()), at(0));
        fails();
        fails();
        heartbeats.ends(KEY, None, at(0));
        fails();
        fails();
        assert!(!heartbeats.failed_too_often(KEY));
        fails();
        assert!(heartbeats.failed_too_often(KEY));
        assert!(!heartbeats.failed_too_often(KEY));
        assert_eq!(heartbeats.cant_check(KEY), None);
    }
}
