use std::cmp::Ordering;

use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use serde_json::Value;

use super::days::{Known, first_day};
use super::item::{Format, Item, ItemState};
use super::reviews::Review;
use crate::daemon::Daemon;

const DRILLS: &str = "no_ai_drills";
const ON: &str = "on";
pub const MOST_A_DAY: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Drills {
    On,
    Off,
}

impl Drills {
    pub fn of(daemon: &Daemon) -> Drills {
        Drills::in_settings(&daemon.settings().values)
    }

    fn in_settings(settings: &Value) -> Drills {
        match settings.get(DRILLS) {
            Some(Value::Bool(true)) => Drills::On,
            Some(Value::String(value)) if value == ON => Drills::On,
            _ => Drills::Off,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Now<'a> {
    pub at: Timestamp,
    pub zone: &'a TimeZone,
    pub drills: Drills,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Turn {
    pub due: Date,
    pub known: Option<Known>,
    order: Order,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Order {
    ChanceToKnowIt(f32),
    New { made: Timestamp },
}

impl Now<'_> {
    pub fn today(&self) -> Date {
        self.day_of(self.at)
    }

    pub fn day_of(&self, at: Timestamp) -> Date {
        self.zone.to_datetime(at).date()
    }

    pub fn left_today<'a>(&self, reviews: impl Iterator<Item = &'a Review>) -> usize {
        let today = self.today();
        let done = reviews.filter(|review| self.day_of(review.at) == today);
        MOST_A_DAY.saturating_sub(done.count())
    }
}

impl Turn {
    pub fn of(item: &Item, made: Timestamp, reviews: &[Review], now: &Now) -> Option<Turn> {
        let is_off = item.head.format == Format::Drill && now.drills == Drills::Off;
        let has_changed = item.head.state == Some(ItemState::Changed);
        if is_off || !(item.is_active() || has_changed) {
            return None;
        }
        let known = Known::after(reviews, now.zone)
            .inspect_err(|error| tracing::warn!(%error, "can't count when an item comes back"))
            .ok()?;
        let order = known.map_or(Order::New { made }, |known| {
            Order::ChanceToKnowIt(known.chance_to_know_it(now.at))
        });
        let due = match known {
            _ if has_changed => now.today(),
            Some(known) => known.due,
            None => first_day(item.head.made.from, made, now.zone),
        };
        Some(Turn { due, known, order })
    }

    pub fn is_ready(&self, now: &Now) -> bool {
        self.due <= now.today()
    }

    pub fn comes_before(&self, other: &Turn) -> Ordering {
        match (self.order, other.order) {
            (Order::ChanceToKnowIt(one), Order::ChanceToKnowIt(other)) => one.total_cmp(&other),
            (Order::New { made: one }, Order::New { made: other }) => one.cmp(&other),
            (Order::ChanceToKnowIt(_), Order::New { .. }) => Ordering::Less,
            (Order::New { .. }, Order::ChanceToKnowIt(_)) => Ordering::Greater,
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::super::fixed_error::FixedError;
    use super::super::item::{MadeFrom, Source, samples::why_a_key};
    use super::super::reviews::Rating;
    use super::*;

    const MADE: &str = "2026-12-01T10:00:00Z";

    fn at(text: &str) -> Timestamp {
        text.parse().unwrap()
    }

    fn now(day: &str) -> Now<'static> {
        static ZONE: TimeZone = TimeZone::UTC;
        Now {
            at: at(&format!("{day}T12:00:00Z")),
            zone: &ZONE,
            drills: Drills::Off,
        }
    }

    fn item(from: MadeFrom) -> Item {
        let mut item = why_a_key(Source::Error(FixedError {
            error: "expected 200".to_string(),
            fix: "+await send()".to_string(),
            passed_with: "npm test".to_string(),
        }));
        item.head.made.from = from;
        item
    }

    fn turn(item: &Item, reviews: &[Review], day: &str) -> Option<Turn> {
        Turn::of(item, at(MADE), reviews, &now(day))
    }

    fn is_ready(item: &Item, reviews: &[Review], day: &str) -> bool {
        turn(item, reviews, day).is_some_and(|turn| turn.is_ready(&now(day)))
    }

    fn review(day: &str, rating: Rating) -> Review {
        Review {
            at: at(&format!("{day}T10:00:00Z")),
            item: "why".to_string(),
            rating,
            seconds: 5,
            arms_worked: None,
            asked_in: None,
        }
    }

    #[test]
    fn an_item_is_ready_from_its_day_on() {
        let surprise = item(MadeFrom::Surprise);
        assert!(!is_ready(&surprise, &[], "2026-12-02"));
        assert!(is_ready(&surprise, &[], "2026-12-03"));
        assert!(is_ready(&surprise, &[], "2027-02-03"));
        assert!(is_ready(&item(MadeFrom::FixedError), &[], "2026-12-01"));
        let known = [review("2026-12-03", Rating::Good)];
        assert!(!is_ready(&surprise, &known, "2026-12-07"));
        assert!(is_ready(&surprise, &known, "2026-12-08"));
    }

    #[test]
    fn drills_are_off_until_you_turn_them_on() {
        for on in [json!("on"), json!(true)] {
            let settings = json!({ "no_ai_drills": on });
            assert_eq!(Drills::in_settings(&settings), Drills::On, "{settings}");
        }
        for off in [json!("off"), json!(false), json!(null), json!("yes")] {
            let settings = json!({ "no_ai_drills": off });
            assert_eq!(Drills::in_settings(&settings), Drills::Off, "{settings}");
        }
        assert_eq!(Drills::in_settings(&json!({})), Drills::Off);
    }

    #[test]
    fn an_item_you_put_aside_has_no_turn_and_a_changed_one_is_ready() {
        let mut own = item(MadeFrom::New);
        for (state, ready) in [
            (ItemState::Flagged, false),
            (ItemState::Later, false),
            (ItemState::Changed, true),
        ] {
            own.head.state = Some(state);
            let known = [review("2026-12-01", Rating::Easy)];
            assert_eq!(is_ready(&own, &known, "2026-12-02"), ready, "{state:?}");
        }
        own.head.state = None;
        own.head.format = Format::Drill;
        assert_eq!(turn(&own, &[], "2026-12-02"), None);
    }

    #[test]
    fn the_ones_you_may_forget_come_first_and_then_the_new_ones() {
        let own = item(MadeFrom::New);
        let order = |one: &[Review], other: &[Review]| {
            let turn = |reviews| turn(&own, reviews, "2026-12-28").unwrap();
            turn(one).comes_before(&turn(other))
        };
        let old = [review("2026-12-02", Rating::Again)];
        let fresh = [review("2026-12-27", Rating::Easy)];
        assert_eq!(order(&old, &fresh), Ordering::Less);
        assert_eq!(order(&[], &fresh), Ordering::Greater);
        assert_eq!(order(&[], &[]), Ordering::Equal);
    }

    #[test]
    fn a_day_has_20_answers_at_most() {
        let reviews = vec![review("2026-12-28", Rating::Good); 15];
        assert_eq!(now("2026-12-28").left_today(reviews.iter()), 5);
        assert_eq!(now("2026-12-29").left_today(reviews.iter()), 20);
        let many = vec![review("2026-12-28", Rating::Good); 25];
        assert_eq!(now("2026-12-28").left_today(many.iter()), 0);
    }
}
