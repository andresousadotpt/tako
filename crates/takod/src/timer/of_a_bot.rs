use std::collections::{BTreeMap, BTreeSet};

use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};
use tako_protocol::bot::{PullRequestChange, StartedBy};

use super::Timer;
use super::webhook::Webhook;

const MOST_STARTS: usize = 12;
const IN_THIS_TIME: SignedDuration = SignedDuration::from_hours(1);
const MOST_CHANGES: usize = 20;
const MOST_EVENTS: usize = 20;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OfABot {
    #[serde(skip_serializing_if = "Option::is_none")]
    in_line: Option<InLine>,
    #[serde(skip_serializing_if = "Option::is_none")]
    paused: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    starts: Vec<Timestamp>,
    #[serde(skip_serializing_if = "Option::is_none")]
    seen: Option<Seen>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub webhook: Option<Webhook>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct InLine {
    since: Timestamp,
    started_by: StartedBy,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Seen {
    PullRequests(BTreeMap<String, Look>),
    Output { command: String, output: String },
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Look {
    pub commit: String,
    pub failed: BTreeSet<String>,
    pub checks_done: bool,
    pub reviews: usize,
    pub comments: usize,
}

impl OfABot {
    pub fn starts_over(&mut self) {
        self.in_line = None;
        self.seen = None;
        self.resume();
    }

    fn resume(&mut self) {
        self.paused = None;
        self.starts = Vec::new();
    }

    pub fn outlives_its_file(&self) -> bool {
        self.paused.is_some() || self.webhook.is_some()
    }

    pub fn joins_line(&mut self, started_by: StartedBy, now: Timestamp) {
        let in_line = match self.in_line.take() {
            Some(InLine {
                since,
                started_by: waits,
            }) => InLine {
                since,
                started_by: with_what_came_later(waits, started_by),
            },
            None => InLine {
                since: now,
                started_by,
            },
        };
        self.in_line = Some(in_line);
    }
}

impl Timer {
    pub fn put_in_line(&mut self, key: &str, started_by: StartedBy, now: Timestamp) {
        self.bot(key).joins_line(started_by, now);
        self.save_or_log();
    }

    pub fn in_line(&self) -> Vec<String> {
        let bots = self.triggers.bots.iter();
        let mut waiting: Vec<(Timestamp, &String)> = bots
            .filter_map(|(key, trigger)| Some((trigger.bot.in_line.as_ref()?.since, key)))
            .collect();
        waiting.sort();
        waiting.into_iter().map(|(_, key)| key.clone()).collect()
    }

    pub fn waits_in_line(&self, key: &str) -> bool {
        self.known_bot(key).is_some_and(|bot| bot.in_line.is_some())
    }

    pub fn leave_line(&mut self, key: &str) -> Option<StartedBy> {
        let trigger = self.triggers.bots.get_mut(key)?;
        let waited = trigger.bot.in_line.take()?;
        self.save_or_log();
        Some(waited.started_by)
    }

    pub fn paused(&self, key: &str) -> Option<String> {
        self.known_bot(key)?.paused.clone()
    }

    pub fn pause(&mut self, key: &str, why: String) {
        let bot = self.bot(key);
        bot.in_line = None;
        bot.paused = Some(why);
        self.save_or_log();
    }

    pub fn resume(&mut self, key: &str) {
        if self.known_bot(key).is_some() {
            self.bot(key).resume();
            self.save_or_log();
        }
    }

    pub fn starts_over(&mut self, key: &str) {
        if self.known_bot(key).is_some() {
            self.bot(key).starts_over();
            self.save_or_log();
        }
    }

    pub fn may_start_again(&mut self, key: &str, now: Timestamp) -> bool {
        let starts = &mut self.bot(key).starts;
        starts.retain(|start| now.duration_since(*start) < IN_THIS_TIME);
        if starts.len() >= MOST_STARTS {
            return false;
        }
        starts.push(now);
        self.save_or_log();
        true
    }

    pub fn seen(&self, key: &str) -> Option<Seen> {
        self.known_bot(key)?.seen.clone()
    }

    pub fn sees(&mut self, key: &str, seen: Seen) {
        let bot = self.bot(key);
        if bot.seen.as_ref() != Some(&seen) {
            bot.seen = Some(seen);
            self.save_or_log();
        }
    }

    pub(super) fn known_bot(&self, key: &str) -> Option<&OfABot> {
        self.triggers.bots.get(key).map(|trigger| &trigger.bot)
    }

    pub(super) fn bot(&mut self, key: &str) -> &mut OfABot {
        let trigger = self.triggers.bots.entry(key.to_string()).or_default();
        &mut trigger.bot
    }
}

fn with_what_came_later(waits: StartedBy, later: StartedBy) -> StartedBy {
    match (waits, later) {
        (StartedBy::PullRequests { changes }, StartedBy::PullRequests { changes: later }) => {
            StartedBy::PullRequests {
                changes: with_later_changes(changes, later),
            }
        }
        (StartedBy::Command { .. }, later @ StartedBy::Command { .. }) => later,
        (
            StartedBy::Webhook { events, left_out },
            StartedBy::Webhook {
                events: later,
                left_out: also_left_out,
            },
        ) => {
            let all = [events, later].concat();
            let older = all.len().saturating_sub(MOST_EVENTS);
            StartedBy::Webhook {
                events: all[older..].to_vec(),
                left_out: left_out + also_left_out + older,
            }
        }
        (waits, _) => waits,
    }
}

fn with_later_changes(
    mut changes: Vec<PullRequestChange>,
    later: Vec<PullRequestChange>,
) -> Vec<PullRequestChange> {
    for change in later {
        match changes.iter_mut().find(|known| known.url == change.url) {
            Some(known) => {
                let what = [known.what.as_slice(), &change.what].concat();
                let older = what.len().saturating_sub(MOST_CHANGES);
                *known = PullRequestChange {
                    what: what[older..].to_vec(),
                    ..change
                };
            }
            None => changes.push(change),
        }
    }
    changes
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use tako_protocol::bot::{PullRequestHead, StartedBy};

    use super::*;
    use crate::timer::Kind;

    const KEY: &str = "fix-ci";

    fn timer(home: &Path) -> Timer {
        Timer::load(home, at(0))
    }

    fn at(minutes: i64) -> Timestamp {
        let start: Timestamp = "2026-12-14T09:00:00Z".parse().unwrap();
        start + SignedDuration::from_mins(minutes)
    }

    fn due_at(text: &str) -> StartedBy {
        StartedBy::Timer {
            due: text.to_string(),
            late: None,
        }
    }

    fn changed(url: &str, what: &[&str]) -> PullRequestChange {
        PullRequestChange {
            url: url.to_string(),
            title: "Retry failed uploads".to_string(),
            number: 12,
            head: Some(PullRequestHead {
                branch: "retry".to_string(),
                commit: format!("commit-{}", what.len()),
            }),
            what: what.iter().map(ToString::to_string).collect(),
        }
    }

    fn pull_requests(changes: Vec<PullRequestChange>) -> StartedBy {
        StartedBy::PullRequests { changes }
    }

    #[test]
    fn the_line_goes_by_arrival_and_each_bot_is_in_it_once() {
        let home = tempfile::tempdir().unwrap();
        let mut before = timer(home.path());
        before.put_in_line("triage", due_at("first"), at(0));
        before.put_in_line(KEY, due_at("second"), at(1));
        before.put_in_line("triage", due_at("third"), at(2));
        let mut timer = timer(home.path());
        assert_eq!(timer.in_line(), ["triage", KEY]);
        assert_eq!(timer.leave_line("triage"), Some(due_at("first")));
        assert_eq!(timer.leave_line("triage"), None);
        assert!(timer.waits_in_line(KEY));
    }

    #[test]
    fn a_bot_that_is_off_or_gone_isnt_in_line() {
        let home = tempfile::tempdir().unwrap();
        let mut timer = timer(home.path());
        timer.put_in_line(KEY, due_at("first"), at(0));
        timer.set_off(Kind::Bots, KEY, true).unwrap();
        assert!(timer.in_line().is_empty());
        timer.put_in_line("triage", due_at("first"), at(0));
        let now = "2026-12-14T09:00:00+00:00[Europe/Lisbon]".parse().unwrap();
        timer.tick(Kind::Bots, &[], &now);
        assert!(timer.in_line().is_empty());
    }

    #[test]
    fn what_changes_while_a_bot_waits_is_in_its_one_run() {
        let home = tempfile::tempdir().unwrap();
        let mut timer = timer(home.path());
        let first = vec![changed("one", &["New commits."])];
        timer.put_in_line(KEY, pull_requests(first), at(0));
        let later = vec![
            changed("two", &["It's merged."]),
            changed("one", &["a", "b"]),
        ];
        timer.put_in_line(KEY, pull_requests(later), at(1));
        let one = PullRequestChange {
            head: changed("one", &["a", "b"]).head,
            ..changed("one", &["New commits.", "a", "b"])
        };
        assert_eq!(
            timer.leave_line(KEY),
            Some(pull_requests(vec![one, changed("two", &["It's merged."])]))
        );
    }

    #[test]
    fn a_bot_that_waits_gets_the_newest_output() {
        let home = tempfile::tempdir().unwrap();
        let mut timer = timer(home.path());
        let output = |text: &str| StartedBy::Command {
            output: text.to_string(),
        };
        timer.put_in_line(KEY, output("api: down"), at(0));
        timer.put_in_line(KEY, output("api: up"), at(1));
        assert_eq!(timer.leave_line(KEY), Some(output("api: up")));
    }

    #[test]
    fn a_bot_that_you_turn_off_forgets_what_it_saw() {
        let home = tempfile::tempdir().unwrap();
        let mut timer = timer(home.path());
        timer.sees(KEY, Seen::PullRequests(BTreeMap::new()));
        timer.resume(KEY);
        assert!(timer.seen(KEY).is_some());
        timer.set_off(Kind::Bots, KEY, true).unwrap();
        assert_eq!(timer.seen(KEY), None);
        timer.sees(KEY, Seen::PullRequests(BTreeMap::new()));
        timer.starts_over(KEY);
        assert_eq!(timer.seen(KEY), None);
    }

    #[test]
    fn twelve_starts_in_an_hour_are_the_most() {
        let home = tempfile::tempdir().unwrap();
        let mut timer = timer(home.path());
        for minute in 0..12 {
            assert!(timer.may_start_again(KEY, at(minute)));
        }
        assert!(!timer.may_start_again(KEY, at(59)));
        assert!(timer.may_start_again(KEY, at(60)));
        assert!(!timer.may_start_again(KEY, at(60)));
        timer.resume(KEY);
        assert!(timer.may_start_again(KEY, at(60)));
    }

    #[test]
    fn a_pause_stays_until_you_start_or_turn_on_the_bot_again() {
        let home = tempfile::tempdir().unwrap();
        let mut before = timer(home.path());
        before.put_in_line(KEY, due_at("first"), at(0));
        before.pause(KEY, "Too many.".to_string());
        assert!(before.in_line().is_empty());
        let mut timer = timer(home.path());
        let now = "2026-12-14T09:00:00+00:00[Europe/Lisbon]".parse().unwrap();
        timer.tick(Kind::Bots, &[], &now);
        assert_eq!(timer.paused(KEY).as_deref(), Some("Too many."));
        timer.set_off(Kind::Bots, KEY, false).unwrap();
        assert_eq!(timer.paused(KEY), None);
    }
}
