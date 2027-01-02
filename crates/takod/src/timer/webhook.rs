use std::io;

use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};
use tako_protocol::bot::StartedBy;

use super::Timer;
use crate::marker;

const KEEPS_DELIVERIES_FOR: SignedDuration = SignedDuration::from_hours(7 * 24);

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Webhook {
    id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reached: Option<Timestamp>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    deliveries: Vec<Delivery>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Delivery {
    id: String,
    signature: String,
    came: Timestamp,
}

#[derive(Debug, Clone, Copy)]
pub struct Signed<'a> {
    pub delivery: &'a str,
    pub signature: &'a str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Taken {
    First,
    Again,
}

impl Webhook {
    fn forget_old_deliveries(&mut self, now: Timestamp) {
        self.deliveries
            .retain(|one| now.duration_since(one.came) < KEEPS_DELIVERIES_FOR);
    }

    fn knows(&self, signed: Signed) -> bool {
        let mut known = self.deliveries.iter();
        known.any(|one| one.id == signed.delivery || one.signature == signed.signature)
    }
}

impl Timer {
    pub fn webhook_id(&mut self, key: &str) -> io::Result<String> {
        if let Some(webhook) = self.known_webhook(key) {
            return Ok(webhook.id.clone());
        }
        let id = marker::random().map_err(io::Error::other)?;
        self.bot(key).webhook = Some(Webhook {
            id: id.clone(),
            ..Webhook::default()
        });
        self.save()?;
        Ok(id)
    }

    pub fn known_webhook_id(&self, key: &str) -> Option<String> {
        self.known_webhook(key).map(|webhook| webhook.id.clone())
    }

    pub fn webhook_was_reached(&self, key: &str) -> Option<Timestamp> {
        self.known_webhook(key)?.reached
    }

    pub fn reach_webhook(&mut self, key: &str, now: Timestamp) {
        if let Some(webhook) = &mut self.bot(key).webhook {
            webhook.reached = Some(now);
            self.save_or_log();
        }
    }

    pub fn take_delivery(
        &mut self,
        key: &str,
        signed: Signed,
        started_by: StartedBy,
        now: Timestamp,
    ) -> io::Result<Taken> {
        let before = self.triggers.clone();
        let Some(webhook) = &mut self.bot(key).webhook else {
            return Err(io::Error::other("the bot has no webhook"));
        };
        webhook.forget_old_deliveries(now);
        if webhook.knows(signed) {
            return Ok(Taken::Again);
        }
        webhook.reached = Some(now);
        webhook.deliveries.push(Delivery {
            id: signed.delivery.to_string(),
            signature: signed.signature.to_string(),
            came: now,
        });
        self.bot(key).joins_line(started_by, now);
        if let Err(error) = self.save() {
            self.triggers = before;
            return Err(error);
        }
        Ok(Taken::First)
    }

    fn known_webhook(&self, key: &str) -> Option<&Webhook> {
        self.known_bot(key)?.webhook.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use tako_protocol::bot::GitHubEvent;

    use super::*;
    use crate::timer::{Kind, TRIGGERS_FILE};

    const KEY: &str = "issue-triage";

    fn at(hours: i64) -> Timestamp {
        let start: Timestamp = "2026-12-14T09:00:00Z".parse().unwrap();
        start + SignedDuration::from_hours(hours)
    }

    fn timer(home: &Path) -> Timer {
        Timer::load(home, at(0))
    }

    fn event(title: &str) -> StartedBy {
        StartedBy::Webhook {
            events: vec![GitHubEvent {
                title: Some(title.to_string()),
                ..GitHubEvent::default()
            }],
            left_out: 0,
        }
    }

    fn signed<'a>(delivery: &'a str, signature: &'a str) -> Signed<'a> {
        Signed {
            delivery,
            signature,
        }
    }

    #[test]
    fn a_webhook_keeps_its_id_also_while_its_file_is_gone() {
        let home = tempfile::tempdir().unwrap();
        let id = timer(home.path()).webhook_id(KEY).unwrap();
        let mut timer = timer(home.path());
        let now = "2026-12-14T09:00:00+00:00[Europe/Lisbon]".parse().unwrap();
        timer.tick(Kind::Bots, &[], &now);
        assert_eq!(timer.webhook_id(KEY).unwrap(), id);
        assert_ne!(timer.webhook_id("other").unwrap(), id);
    }

    #[test]
    fn a_delivery_counts_once_by_its_id_and_by_its_signature() {
        let home = tempfile::tempdir().unwrap();
        let mut timer = timer(home.path());
        timer.webhook_id(KEY).unwrap();
        let mut take = |signed, hours| {
            timer
                .take_delivery(KEY, signed, event("Crash"), at(hours))
                .unwrap()
        };
        assert_eq!(take(signed("one", "a"), 0), Taken::First);
        assert_eq!(take(signed("one", "b"), 1), Taken::Again);
        assert_eq!(take(signed("two", "a"), 1), Taken::Again);
        assert_eq!(take(signed("two", "b"), 1), Taken::First);
        assert_eq!(take(signed("one", "a"), 7 * 24), Taken::First);
    }

    #[test]
    fn what_comes_while_a_bot_waits_is_in_its_one_run() {
        let home = tempfile::tempdir().unwrap();
        let mut timer = timer(home.path());
        timer.webhook_id(KEY).unwrap();
        for number in 0..22 {
            let number = number.to_string();
            timer
                .take_delivery(KEY, signed(&number, &number), event(&number), at(0))
                .unwrap();
        }
        let Some(StartedBy::Webhook { events, left_out }) = timer.leave_line(KEY) else {
            panic!("it isn't in line");
        };
        assert_eq!((events.len(), left_out), (20, 2));
        assert_eq!(events[0].title.as_deref(), Some("2"));
    }

    #[test]
    fn an_event_that_cant_be_saved_isnt_taken() {
        let home = tempfile::tempdir().unwrap();
        let mut timer = timer(home.path());
        timer.webhook_id(KEY).unwrap();
        let file = home.path().join(TRIGGERS_FILE);
        std::fs::remove_file(&file).unwrap();
        std::fs::create_dir(&file).unwrap();
        let taken = timer.take_delivery(KEY, signed("one", "a"), event("Crash"), at(0));
        assert!(taken.is_err());
        assert!(!timer.waits_in_line(KEY));
        std::fs::remove_dir(&file).unwrap();
        let taken = timer.take_delivery(KEY, signed("one", "a"), event("Crash"), at(0));
        assert_eq!(taken.unwrap(), Taken::First);
    }
}
