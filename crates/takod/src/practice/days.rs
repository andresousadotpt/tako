use std::iter;

use fsrs::{FSRS, FSRSError, FSRSItem, FSRSReview, MemoryState};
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
        let Some(last) = reviews.last() else {
            return Ok(None);
        };
        let scheduler = FSRS::default();
        let memory = scheduler.memory_state(history(reviews), None)?;
        let most = most_days(reviews.len() == 1);
        Ok(Some(Known::with(&scheduler, memory, last.at, most, zone)))
    }

    pub fn next(
        before: Option<Known>,
        rating: Rating,
        at: Timestamp,
        zone: &TimeZone,
    ) -> Result<Known, FSRSError> {
        let review = FSRSReview {
            rating: number_of(rating),
            delta_t: before.map_or(0.0, |known| days_between(known.last, at)),
        };
        let scheduler = FSRS::default();
        let reviews = FSRSItem {
            reviews: vec![review],
        };
        let memory = scheduler.memory_state(reviews, before.map(|known| known.memory))?;
        let most = most_days(before.is_none());
        Ok(Known::with(&scheduler, memory, at, most, zone))
    }

    fn with(
        scheduler: &FSRS,
        memory: MemoryState,
        last: Timestamp,
        most_days: i32,
        zone: &TimeZone,
    ) -> Known {
        let interval = scheduler.next_interval_for_state(memory, CHANCE_TO_KNOW_IT);
        let days = whole_days(interval).clamp(1, most_days);
        Known {
            memory,
            last,
            due: day_after(last, days, zone),
        }
    }

    pub fn chance_to_know_it(&self, now: Timestamp) -> f32 {
        FSRS::default().current_retrievability(self.memory, days_between(self.last, now))
    }
}

fn history(reviews: &[Review]) -> FSRSItem {
    let days_before = iter::once(0.0).chain(
        reviews
            .windows(2)
            .map(|pair| days_between(pair[0].at, pair[1].at)),
    );
    let reviews = reviews.iter().zip(days_before);
    FSRSItem {
        reviews: reviews
            .map(|(review, delta_t)| FSRSReview {
                rating: number_of(review.rating),
                delta_t,
            })
            .collect(),
    }
}

fn number_of(rating: Rating) -> u32 {
    match rating {
        Rating::Again => 1,
        Rating::Hard => 2,
        Rating::Good => 3,
        Rating::Easy => 4,
    }
}

fn most_days(is_the_first_answer: bool) -> i32 {
    if is_the_first_answer {
        MOST_DAYS_AFTER_THE_FIRST
    } else {
        MOST_DAYS
    }
}

fn days_between(before: Timestamp, after: Timestamp) -> f32 {
    let seconds = after.duration_since(before).as_secs_f32();
    (seconds / SECONDS_IN_A_DAY).max(0.0)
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
            arms_worked: None,
            asked_in: None,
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
    fn the_whole_history_gives_the_same_as_one_answer_at_a_time() {
        let ratings = [
            Rating::Good,
            Rating::Again,
            Rating::Hard,
            Rating::Easy,
            Rating::Good,
        ];
        let days = [
            "2026-12-01",
            "2026-12-06",
            "2026-12-06",
            "2026-12-09",
            "2027-02-01",
        ];
        let reviews: Vec<Review> = days
            .into_iter()
            .zip(ratings)
            .map(|(day, rating)| review(day, rating))
            .collect();
        for answers in 1..=reviews.len() {
            let mut one_at_a_time = None;
            for own in &reviews[..answers] {
                let next = Known::next(one_at_a_time, own.rating, own.at, &TimeZone::UTC);
                one_at_a_time = Some(next.unwrap());
            }
            let at_once = Known::after(&reviews[..answers], &TimeZone::UTC).unwrap();
            assert_eq!(at_once, one_at_a_time, "after {answers} answers");
        }
    }

    #[test]
    fn the_days_are_those_of_the_scheduler() {
        let before = Known::after(&[review("2026-12-01", Rating::Good)], &TimeZone::UTC);
        let before = before.unwrap().unwrap();
        let now = at("2026-12-06T10:00:00Z");
        let states = FSRS::default()
            .next_states_with_elapsed_days(Some(before.memory), CHANCE_TO_KNOW_IT, 5.0)
            .unwrap();
        for (rating, state) in [
            (Rating::Again, states.again),
            (Rating::Hard, states.hard),
            (Rating::Good, states.good),
            (Rating::Easy, states.easy),
        ] {
            let next = Known::next(Some(before), rating, now, &TimeZone::UTC).unwrap();
            assert_eq!(next.memory, state.memory);
            let days = whole_days(state.interval).clamp(1, MOST_DAYS);
            assert_eq!(next.due, day_after(now, days, &TimeZone::UTC));
        }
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
