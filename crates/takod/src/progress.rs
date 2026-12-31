mod levels;
mod month;
mod numbers;
mod pet;

use std::io;
use std::path::Path;

use jiff::Timestamp;
use jiff::tz::TimeZone;
use tako_protocol::progress::ProgressMonthResult;
use tako_protocol::storage::RepoId;

use crate::learner::Learner;
use crate::learner::concepts::Concepts;
use crate::practice::{PRACTICE, REVIEWS_FILE, Review, ReviewLog, Shelf};
use crate::pull_requests::merged_log;
use crate::repos_with::repos_with;
use levels::ConceptLevel;
pub use month::Months;

pub struct Practiced {
    pub repo: Option<RepoId>,
    pub review: Review,
}

pub fn month(
    home: &Path,
    learner: &Learner,
    now: Timestamp,
    zone: &TimeZone,
) -> io::Result<ProgressMonthResult> {
    let months = Months::at(now, zone).map_err(io::Error::other)?;
    let merged = merged_log::every(home)?;
    let practiced = practiced(home);
    let concepts = Concepts::read_or_none(home);
    let to_practice = concepts_to_practice(home)?;
    Ok(learner.every_line(|lines| {
        let levels = ConceptLevel::of_each(&concepts, lines, &months);
        ProgressMonthResult {
            first_day: months.first_day.to_string(),
            shipped: numbers::shipped(&merged, &months),
            predictions: numbers::predictions(lines, &months),
            concepts: numbers::proven(&levels),
            practice: numbers::practice(&practiced, &months),
            learning_took: numbers::learning_time(lines, &months),
            pet: pet::of(&levels, &to_practice),
        }
    }))
}

fn practiced(home: &Path) -> Vec<Practiced> {
    let repos = repos_with(REVIEWS_FILE, home).into_iter().map(Some);
    let of_one = |repo: Option<RepoId>| {
        let log = ReviewLog::of(home, repo.as_ref());
        let reviews = log.all().cloned();
        let own = reviews.map(|review| Practiced {
            repo: repo.clone(),
            review,
        });
        own.collect::<Vec<_>>()
    };
    repos.chain([None]).flat_map(of_one).collect()
}

fn concepts_to_practice(home: &Path) -> io::Result<Vec<String>> {
    let repos = repos_with(PRACTICE, home).into_iter().map(Some);
    let mut concepts = Vec::new();
    for repo in repos.chain([None]) {
        let items = Shelf::of(home, repo.as_ref()).all()?.into_iter();
        let readable = items.filter_map(|own| own.item.ok());
        concepts.extend(readable.flat_map(|item| item.head.concepts));
    }
    Ok(concepts)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::time::Instant;

    use time::macros::datetime;

    use super::*;
    use crate::learner::events::Outcome;
    use crate::learner::test_events::{Story, sure};
    use crate::practice::Rating;

    fn write_a_year(home: &Path, repo: &RepoId) {
        let folder = home.join("repos").join(&repo.0);
        fs::create_dir_all(&folder).unwrap();
        let mut story = Story::starts(datetime!(2026-01-01 09:00 UTC));
        for number in 0..11_000 {
            story = story.next_task().then(sure(Outcome::Right));
            story.now -= time::Duration::minutes(15);
            let newest = story.events.last_mut().unwrap();
            newest.event.concepts = vec![format!("concept {}", number % 200)];
        }
        let line = |own: &crate::learner::events::Happened| {
            serde_json::to_string(&own.event).unwrap() + "\n"
        };
        let events: String = story.events.iter().map(line).collect();
        fs::write(folder.join("events.jsonl"), events).unwrap();
        let review = |number: i64| Review {
            at: Timestamp::from_second(1_767_225_600 + number * 4_300).unwrap(),
            item: format!("item-{}", number % 900),
            rating: Rating::Good,
            seconds: 9,
            arms_worked: Some(true),
            asked_in: None,
        };
        let line = |own: Review| serde_json::to_string(&own).unwrap() + "\n";
        let reviews: String = (0..7_300).map(review).map(line).collect();
        fs::write(folder.join(REVIEWS_FILE), reviews).unwrap();
    }

    #[test]
    #[ignore = "measures the speed: run it in a release build"]
    fn a_year_of_events_and_reviews() {
        let home = tempfile::tempdir().unwrap();
        write_a_year(home.path(), &RepoId("github.com/acme/api".to_string()));
        let learner = Learner::new(home.path());
        let now = "2026-12-31T12:00:00Z".parse().unwrap();
        for round in 0..3 {
            let started = Instant::now();
            let counted = month(home.path(), &learner, now, &TimeZone::UTC).unwrap();
            let took = started.elapsed();
            println!(
                "round {round}: {} proven in {took:?}",
                counted.concepts.proven
            );
        }
    }
}
