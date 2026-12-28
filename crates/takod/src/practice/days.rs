use fsrs::{FSRS, FSRSError, ItemState as Next, MemoryState};
use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan};

use super::item::MadeFrom;
use super::reviews::{Rating, Review};

const CHANCE_TO_KNOW_IT: f32 = 0.9;
const MOST_DAYS_AFTER_THE_FIRST: i32 = 14;
const MOST_DAYS: i32 = 10 * 365;
const DAYS_AFTER_YOU_SAW_THE_ANSWER: i32 = 2;
const SECONDS_IN_A_DAY: f32 = 86_400.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Known {
    memory: MemoryState,
    last: Timestamp,
    pub due: Date,
}

impl Known {
    pub fn after(reviews: &[Review], zone: &TimeZone) -> Result<Option<Known>, FSRSError> {
        let mut known = None;
        for review in reviews {
            known = Some(Known::next(known, review.rating, review.at, zone)?);
        }
        Ok(known)
    }

    pub fn next(
        before: Option<Known>,
        rating: Rating,
        at: Timestamp,
        zone: &TimeZone,
    ) -> Result<Known, FSRSError> {
        let elapsed = before.map_or(0.0, |known| known.days_since(at));
        let memory = before.map(|known| known.memory);
        let next =
            FSRS::default().next_states_with_elapsed_days(memory, CHANCE_TO_KNOW_IT, elapsed)?;
        let Next { memory, interval } = match rating {
            Rating::Again => next.again,
            Rating::Hard => next.hard,
            Rating::Good => next.good,
            Rating::Easy => next.easy,
        };
        let most = if before.is_none() {
            MOST_DAYS_AFTER_THE_FIRST
        } else {
            MOST_DAYS
        };
        let days = whole_days(interval).clamp(1, most);
        Ok(Known {
            memory,
            last: at,
            due: day_after(at, days, zone),
        })
    }

    pub fn chance_to_know_it(&self, now: Timestamp) -> f32 {
        FSRS::default().current_retrievability(self.memory, self.days_since(now))
    }

    fn days_since(&self, now: Timestamp) -> f32 {
        let seconds = now.duration_since(self.last).as_secs_f32();
        (seconds / SECONDS_IN_A_DAY).max(0.0)
    }
}

pub fn first_day(from: MadeFrom, made: Timestamp, zone: &TimeZone) -> Date {
    let days = match from {
        MadeFrom::New | MadeFrom::FixedError => 0,
        MadeFrom::Surprise | MadeFrom::LuckyGuess | MadeFrom::Missed | MadeFrom::YourNote => {
            DAYS_AFTER_YOU_SAW_THE_ANSWER
        }
    };
    day_after(made, days, zone)
}

fn day_after(at: Timestamp, days: i32, zone: &TimeZone) -> Date {
    zone.to_datetime(at).date().saturating_add(days.days())
}

#[expect(clippy::cast_possible_truncation)]
fn whole_days(interval: f32) -> i32 {
    interval.round() as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> Timestamp {
        text.parse().unwrap()
    }

    fn review(day: &str, rating: Rating) -> Review {
        Review {
            at: at(&format!("{day}T10:00:00Z")),
            item: "why".to_string(),
            rating,
            seconds: 5,
        }
    }

    fn due(reviews: &[Review]) -> String {
        let known = Known::after(reviews, &TimeZone::UTC).unwrap();
        known.unwrap().due.to_string()
    }

    #[test]
    fn the_first_answer_sets_the_first_wait() {
        let after = |rating| due(&[review("2026-12-01", rating)]);
        assert_eq!(after(Rating::Again), "2026-12-02");
        assert_eq!(after(Rating::Hard), "2026-12-02");
        assert_eq!(after(Rating::Good), "2026-12-06");
        assert_eq!(after(Rating::Easy), "2026-12-15");
    }

    #[test]
    fn the_wait_grows_when_you_know_it_and_shrinks_when_you_forgot() {
        let first = review("2026-12-01", Rating::Good);
        let known = due(&[first.clone(), review("2026-12-06", Rating::Good)]);
        assert!(known.as_str() > "2026-12-11", "{known}");
        let forgot = due(&[first, review("2026-12-06", Rating::Again)]);
        assert!(forgot.as_str() < known.as_str(), "{forgot}");
    }

    #[test]
    fn you_forget_a_little_every_day() {
        let reviews = [review("2026-12-01", Rating::Good)];
        let known = Known::after(&reviews, &TimeZone::UTC).unwrap().unwrap();
        let soon = known.chance_to_know_it(at("2026-12-02T10:00:00Z"));
        let later = known.chance_to_know_it(at("2026-12-20T10:00:00Z"));
        assert!(later < soon && soon <= 1.0, "{soon} {later}");
        assert!(known.chance_to_know_it(at("2026-11-01T10:00:00Z")) <= 1.0);
    }

    #[test]
    fn a_day_is_a_day_on_your_calendar() {
        let tokyo = TimeZone::fixed(jiff::tz::offset(9));
        let evening = at("2026-12-28T20:00:00Z");
        let day = |from, zone: &TimeZone| first_day(from, evening, zone).to_string();
        assert_eq!(day(MadeFrom::FixedError, &TimeZone::UTC), "2026-12-28");
        assert_eq!(day(MadeFrom::Surprise, &TimeZone::UTC), "2026-12-30");
        assert_eq!(day(MadeFrom::Surprise, &tokyo), "2026-12-31");
    }
}
