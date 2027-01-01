use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use jiff::{SignedDuration, Timestamp, ZonedDateTime};
use serde::{Deserialize, Serialize};
use tako_protocol::bot::StartedBy;
use tako_protocol::schedule::Late;
use tako_protocol::storage::RepoId;
use tokio::sync::Notify;
use tokio::time::timeout;

use crate::atomic;
use crate::cron::Cron;
use crate::daemon::Daemon;

pub const TRIGGERS_FILE: &str = "triggers.json";
const BROKEN_FILE: &str = "triggers.broken.json";
const LATE_AFTER: SignedDuration = SignedDuration::from_secs(60);

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Triggers {
    bots: BTreeMap<String, Trigger>,
    schedules: BTreeMap<String, Trigger>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Bots,
    Schedules,
}

impl Triggers {
    fn of(&self, kind: Kind) -> &BTreeMap<String, Trigger> {
        match kind {
            Kind::Bots => &self.bots,
            Kind::Schedules => &self.schedules,
        }
    }

    fn of_mut(&mut self, kind: Kind) -> &mut BTreeMap<String, Trigger> {
        match kind {
            Kind::Bots => &mut self.bots,
            Kind::Schedules => &mut self.schedules,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct Trigger {
    #[serde(default)]
    cron: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    since: Option<Timestamp>,
    #[serde(default, skip_serializing_if = "is_false")]
    off: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    in_line: Option<InLine>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct InLine {
    since: Timestamp,
    started_by: StartedBy,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Watched {
    pub key: String,
    pub runs_at: Option<Cron>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Due {
    pub key: String,
    pub at: Timestamp,
    pub late: Option<Late>,
}

#[derive(Debug)]
pub struct Timer {
    path: PathBuf,
    started: Timestamp,
    triggers: Triggers,
}

impl Timer {
    pub fn load(home: &Path, started: Timestamp) -> Timer {
        let path = home.join(TRIGGERS_FILE);
        let triggers = read(&path).unwrap_or_else(|error| {
            tracing::error!(%error, "can't read triggers.json, so each time counts from now");
            let kept = fs::rename(&path, path.with_file_name(BROKEN_FILE));
            if let Err(error) = kept {
                tracing::error!(%error, "can't keep the broken triggers.json");
            }
            Triggers::default()
        });
        Timer {
            path,
            started,
            triggers,
        }
    }

    pub fn keys(&self, kind: Kind) -> Vec<String> {
        self.triggers.of(kind).keys().cloned().collect()
    }

    pub fn is_off(&self, kind: Kind, key: &str) -> bool {
        let trigger = self.triggers.of(kind).get(key);
        trigger.is_some_and(|trigger| trigger.off)
    }

    pub fn set_off(&mut self, kind: Kind, key: &str, off: bool) -> io::Result<()> {
        let before = self.triggers.clone();
        let all = self.triggers.of_mut(kind);
        let trigger = all.entry(key.to_string()).or_default();
        trigger.off = off;
        trigger.since = None;
        trigger.in_line = None;
        self.save().inspect_err(|_| self.triggers = before)
    }

    pub fn forget(&mut self, kind: Kind, key: &str) {
        if self.triggers.of_mut(kind).remove(key).is_some() {
            self.save_or_log();
        }
    }

    pub fn put_in_line(&mut self, key: &str, started_by: StartedBy, now: Timestamp) {
        let trigger = self.triggers.bots.entry(key.to_string()).or_default();
        if trigger.in_line.is_none() {
            trigger.in_line = Some(InLine {
                since: now,
                started_by,
            });
            self.save_or_log();
        }
    }

    pub fn in_line(&self) -> Vec<String> {
        let bots = self.triggers.bots.iter();
        let mut waiting: Vec<(Timestamp, &String)> = bots
            .filter_map(|(key, trigger)| Some((trigger.in_line.as_ref()?.since, key)))
            .collect();
        waiting.sort();
        waiting.into_iter().map(|(_, key)| key.clone()).collect()
    }

    pub fn waits_in_line(&self, key: &str) -> bool {
        let trigger = self.triggers.bots.get(key);
        trigger.is_some_and(|trigger| trigger.in_line.is_some())
    }

    pub fn leave_line(&mut self, key: &str) -> Option<StartedBy> {
        let trigger = self.triggers.bots.get_mut(key)?;
        let waited = trigger.in_line.take()?;
        self.save_or_log();
        Some(waited.started_by)
    }

    pub fn tick(&mut self, kind: Kind, watched: &[Watched], now: &ZonedDateTime) -> Vec<Due> {
        let before = self.triggers.clone();
        self.pause_the_missing(kind, watched);
        let due = watched
            .iter()
            .filter_map(|one| self.look_at(kind, one, now))
            .collect();
        if self.triggers != before {
            self.save_or_log();
        }
        due
    }

    fn pause_the_missing(&mut self, kind: Kind, watched: &[Watched]) {
        let watched: HashSet<&str> = watched.iter().map(|one| one.key.as_str()).collect();
        self.triggers.of_mut(kind).retain(|key, trigger| {
            let is_there = watched.contains(key.as_str());
            if !is_there {
                trigger.since = None;
            }
            is_there || trigger.off
        });
    }

    fn look_at(&mut self, kind: Kind, watched: &Watched, now: &ZonedDateTime) -> Option<Due> {
        let all = self.triggers.of_mut(kind);
        let trigger = all.entry(watched.key.clone()).or_default();
        let Some(cron) = watched.runs_at.as_ref().filter(|_| !trigger.off) else {
            trigger.since = None;
            return None;
        };
        let counts_from = trigger
            .since
            .filter(|since| trigger.cron == cron.line() && *since <= now.timestamp());
        let Some(since) = counts_from else {
            trigger.since = Some(now.timestamp());
            trigger.cron = cron.line().to_string();
            return None;
        };
        let at = cron.last_until(now)?.timestamp();
        if at <= since {
            return None;
        }
        trigger.since = Some(at);
        Some(Due {
            key: watched.key.clone(),
            at,
            late: self.late(at, now.timestamp()),
        })
    }

    fn late(&self, due: Timestamp, now: Timestamp) -> Option<Late> {
        if now.duration_since(due) <= LATE_AFTER {
            return None;
        }
        Some(if due < self.started {
            Late::NotRunning
        } else {
            Late::Asleep
        })
    }

    fn save_or_log(&self) {
        if let Err(error) = self.save() {
            tracing::error!(%error, "can't write triggers.json");
        }
    }

    fn save(&self) -> io::Result<()> {
        let text = serde_json::to_string_pretty(&self.triggers)?;
        atomic::replace_file(&self.path, format!("{text}\n").as_bytes())
    }
}

pub fn keep_looking<Looked>(
    daemon: &Arc<Daemon>,
    look_now: Arc<Notify>,
    look: impl Fn(Arc<Daemon>) -> Looked + Send + 'static,
) where
    Looked: Future<Output = Option<SignedDuration>> + Send,
{
    let daemon = Arc::downgrade(daemon);
    tokio::spawn(async move {
        while let Some(daemon) = daemon.upgrade().filter(|daemon| !daemon.is_stopping()) {
            let gap = daemon.config().look_at_the_clock_every;
            let until_the_next = match daemon.refuse_new_work() {
                Ok(()) => look(daemon).await,
                Err(_) => None,
            };
            let wait = until_the_next.and_then(|wait| Duration::try_from(wait).ok());
            let wait = wait.map_or(gap, |wait| wait.min(gap));
            let _ = timeout(wait, look_now.notified()).await;
        }
    });
}

pub fn key_of(repo: Option<&RepoId>, name: &str) -> String {
    match repo {
        Some(repo) => format!("{}/{name}", repo.0),
        None => name.to_string(),
    }
}

pub fn repo_of(key: &str) -> Option<RepoId> {
    let (repo, _) = key.rsplit_once('/')?;
    Some(RepoId(repo.to_string()))
}

pub fn next_due(watched: &[Watched], now: &ZonedDateTime) -> Option<SignedDuration> {
    watched
        .iter()
        .filter_map(|one| one.runs_at.as_ref()?.next_after(now))
        .map(|next| next.timestamp().duration_since(now.timestamp()))
        .min()
}

fn read(path: &Path) -> io::Result<Triggers> {
    match fs::read(path) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Triggers::default()),
        Err(error) => Err(error),
    }
}

fn is_false(value: &bool) -> bool {
    !value
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "backup";

    struct Setup {
        home: tempfile::TempDir,
        timer: Timer,
    }

    fn at(text: &str) -> ZonedDateTime {
        format!("{text}[Europe/Lisbon]").parse().unwrap()
    }

    fn watched(line: &str) -> Vec<Watched> {
        vec![Watched {
            key: KEY.to_string(),
            runs_at: Some(Cron::parse(line).unwrap()),
        }]
    }

    fn paused() -> Vec<Watched> {
        vec![Watched {
            key: KEY.to_string(),
            runs_at: None,
        }]
    }

    impl Setup {
        fn started(text: &str) -> Setup {
            let home = tempfile::tempdir().unwrap();
            let timer = Timer::load(home.path(), at(text).timestamp());
            Setup { home, timer }
        }

        fn start_again(&mut self, text: &str) {
            self.timer = Timer::load(self.home.path(), at(text).timestamp());
        }

        fn tick(&mut self, line: &str, now: &str) -> Vec<(Timestamp, Option<Late>)> {
            let due = self.timer.tick(Kind::Schedules, &watched(line), &at(now));
            due.into_iter().map(|due| (due.at, due.late)).collect()
        }
    }

    fn due_at(text: &str) -> StartedBy {
        StartedBy::Timer {
            due: text.to_string(),
            late: None,
        }
    }

    impl Setup {
        fn put_in_line(&mut self, key: &str, text: &str) {
            let now = at(text).timestamp();
            self.timer.put_in_line(key, due_at(text), now);
        }
    }

    #[test]
    fn the_line_goes_by_arrival_and_each_bot_is_in_it_once() {
        let mut setup = Setup::started("2026-12-14T08:00:00+00:00");
        let (first, second) = ("2026-12-14T09:00:00+00:00", "2026-12-14T10:00:00+00:00");
        setup.put_in_line("triage", first);
        setup.put_in_line(KEY, second);
        setup.put_in_line("triage", second);
        setup.start_again("2026-12-14T11:00:00+00:00");
        assert_eq!(setup.timer.in_line(), ["triage", KEY]);
        assert_eq!(setup.timer.leave_line("triage"), Some(due_at(first)));
        assert_eq!(setup.timer.leave_line("triage"), None);
        assert!(setup.timer.waits_in_line(KEY));
    }

    #[test]
    fn a_bot_that_is_off_or_gone_isnt_in_line() {
        let mut setup = Setup::started("2026-12-14T08:00:00+00:00");
        let now = "2026-12-14T09:00:00+00:00";
        setup.put_in_line(KEY, now);
        setup.timer.set_off(Kind::Bots, KEY, true).unwrap();
        assert!(setup.timer.in_line().is_empty());
        setup.put_in_line("triage", now);
        setup.timer.tick(Kind::Bots, &[], &at(now));
        assert!(setup.timer.in_line().is_empty());
    }

    const DAILY: &str = "0 3 * * *";

    #[test]
    fn a_new_schedule_has_no_past() {
        let mut setup = Setup::started("2026-12-14T08:00:00+00:00");
        assert_eq!(setup.tick(DAILY, "2026-12-14T08:00:00+00:00"), []);
        assert_eq!(setup.tick(DAILY, "2026-12-15T02:59:59+00:00"), []);
        let three = at("2026-12-15T03:00:00+00:00").timestamp();
        assert_eq!(
            setup.tick(DAILY, "2026-12-15T03:00:00+00:00"),
            [(three, None)]
        );
        assert_eq!(setup.tick(DAILY, "2026-12-15T03:00:30+00:00"), []);
    }

    #[test]
    fn times_missed_by_a_sleep_count_as_one() {
        let mut setup = Setup::started("2026-12-14T08:00:00+00:00");
        setup.tick(DAILY, "2026-12-14T08:00:00+00:00");
        let newest = at("2026-12-17T03:00:00+00:00").timestamp();
        assert_eq!(
            setup.tick(DAILY, "2026-12-17T08:14:00+00:00"),
            [(newest, Some(Late::Asleep))]
        );
        assert_eq!(setup.tick(DAILY, "2026-12-17T08:14:30+00:00"), []);
    }

    #[test]
    fn a_time_before_takod_started_says_that_it_wasnt_running() {
        let mut setup = Setup::started("2026-12-14T08:00:00+00:00");
        setup.tick(DAILY, "2026-12-14T08:00:00+00:00");
        setup.start_again("2026-12-15T09:00:00+00:00");
        let missed = at("2026-12-15T03:00:00+00:00").timestamp();
        assert_eq!(
            setup.tick(DAILY, "2026-12-15T09:00:01+00:00"),
            [(missed, Some(Late::NotRunning))]
        );
        setup.start_again("2026-12-15T10:00:00+00:00");
        assert_eq!(setup.tick(DAILY, "2026-12-15T10:00:01+00:00"), []);
    }

    #[test]
    fn a_new_cron_line_counts_from_now() {
        let mut setup = Setup::started("2026-12-14T08:00:00+00:00");
        setup.tick(DAILY, "2026-12-14T08:00:00+00:00");
        assert_eq!(setup.tick("0 9 * * *", "2026-12-15T10:00:00+00:00"), []);
        assert_eq!(
            setup.tick("0 9 * * *", "2026-12-16T09:00:00+00:00").len(),
            1
        );
    }

    #[test]
    fn a_schedule_that_was_off_or_broken_counts_from_when_it_works_again() {
        let mut setup = Setup::started("2026-12-14T08:00:00+00:00");
        setup.tick(DAILY, "2026-12-14T08:00:00+00:00");
        setup.timer.set_off(Kind::Schedules, KEY, true).unwrap();
        assert_eq!(setup.tick(DAILY, "2026-12-15T03:00:00+00:00"), []);
        setup.start_again("2026-12-15T04:00:00+00:00");
        assert!(setup.timer.is_off(Kind::Schedules, KEY));
        setup.timer.set_off(Kind::Schedules, KEY, false).unwrap();
        assert_eq!(setup.tick(DAILY, "2026-12-15T08:00:00+00:00"), []);
        setup
            .timer
            .tick(Kind::Schedules, &paused(), &at("2026-12-15T09:00:00+00:00"));
        assert_eq!(setup.tick(DAILY, "2026-12-16T08:00:00+00:00"), []);
    }

    #[test]
    fn a_missing_file_keeps_only_that_you_turned_it_off() {
        let mut setup = Setup::started("2026-12-14T08:00:00+00:00");
        setup.tick(DAILY, "2026-12-14T08:00:00+00:00");
        setup
            .timer
            .tick(Kind::Schedules, &[], &at("2026-12-14T09:00:00+00:00"));
        assert!(setup.timer.keys(Kind::Schedules).is_empty());
        setup.timer.set_off(Kind::Schedules, KEY, true).unwrap();
        setup
            .timer
            .tick(Kind::Schedules, &[], &at("2026-12-14T09:00:00+00:00"));
        assert!(setup.timer.is_off(Kind::Schedules, KEY));
        setup.timer.forget(Kind::Schedules, KEY);
        assert!(!setup.timer.is_off(Kind::Schedules, KEY));
    }

    #[test]
    fn a_bot_and_a_schedule_with_one_name_have_their_own_switch() {
        let mut setup = Setup::started("2026-12-14T08:00:00+00:00");
        setup.timer.set_off(Kind::Bots, KEY, true).unwrap();
        setup.start_again("2026-12-14T09:00:00+00:00");
        assert!(setup.timer.is_off(Kind::Bots, KEY));
        assert!(!setup.timer.is_off(Kind::Schedules, KEY));
    }

    #[test]
    fn a_file_from_before_bots_still_reads() {
        let home = tempfile::tempdir().unwrap();
        let file = home.path().join(TRIGGERS_FILE);
        fs::write(file, r#"{ "schedules": { "backup": { "off": true } } }"#).unwrap();
        let timer = Timer::load(home.path(), at("2026-12-14T08:00:00+00:00").timestamp());
        assert!(timer.is_off(Kind::Schedules, KEY));
    }

    #[test]
    fn a_clock_that_goes_back_counts_from_now() {
        let mut setup = Setup::started("2026-12-14T08:00:00+00:00");
        setup.tick(DAILY, "2026-12-20T08:00:00+00:00");
        assert_eq!(setup.tick(DAILY, "2026-12-14T08:00:00+00:00"), []);
        assert_eq!(setup.tick(DAILY, "2026-12-15T03:00:00+00:00").len(), 1);
    }

    #[test]
    fn a_new_time_zone_moves_the_next_time() {
        let mut setup = Setup::started("2026-12-14T08:00:00+00:00");
        setup.tick(DAILY, "2026-12-14T08:00:00+00:00");
        let in_tokyo =
            |text: &str| -> ZonedDateTime { format!("{text}+09:00[Asia/Tokyo]").parse().unwrap() };
        let before = setup.timer.tick(
            Kind::Schedules,
            &watched(DAILY),
            &in_tokyo("2026-12-15T02:59:00"),
        );
        assert_eq!(before, []);
        let due = setup.timer.tick(
            Kind::Schedules,
            &watched(DAILY),
            &in_tokyo("2026-12-15T03:00:00"),
        );
        assert_eq!(due[0].at, in_tokyo("2026-12-15T03:00:00").timestamp());
    }

    #[test]
    fn a_broken_file_is_kept_and_counts_from_now() {
        let home = tempfile::tempdir().unwrap();
        fs::write(home.path().join(TRIGGERS_FILE), "{\"schedules\": [").unwrap();
        let now = at("2026-12-14T08:00:00+00:00");
        let mut timer = Timer::load(home.path(), now.timestamp());
        assert_eq!(timer.tick(Kind::Schedules, &watched(DAILY), &now), []);
        let kept = fs::read_to_string(home.path().join(BROKEN_FILE)).unwrap();
        assert_eq!(kept, "{\"schedules\": [");
        assert!(read(&home.path().join(TRIGGERS_FILE)).is_ok());
    }

    #[test]
    fn the_next_due_time_is_the_closest_one() {
        let mut both = watched(DAILY);
        both.extend(watched("*/15 * * * *"));
        both.extend(paused());
        let wait = next_due(&both, &at("2026-12-14T08:05:00+00:00"));
        assert_eq!(wait, Some(SignedDuration::from_mins(10)));
        assert_eq!(next_due(&paused(), &at("2026-12-14T08:05:00+00:00")), None);
    }
}
