use std::cmp::Reverse;
use std::collections::HashSet;

use tako_protocol::progress::{NextTentacle, Pet, Tentacle};

use super::levels::ConceptLevel;
use crate::learner::HIGHEST;
use crate::learner::concepts::Key;

const MOST_TENTACLES: usize = 8;
const CAN_BE_NEXT_FROM: u8 = 3;

pub fn of(levels: &[ConceptLevel], to_practice: &[String]) -> Pet {
    let mut newest_first: Vec<&ConceptLevel> = levels.iter().collect();
    newest_first.sort_by_key(|own| Reverse(own.last_proven));
    let mastered = newest_first.iter().filter(|own| own.level == HIGHEST);
    let how_many = mastered.clone().count();
    let tentacles = mastered.map(|own| Tentacle {
        concept: own.name.clone(),
        check_is_due: own.check_is_due,
    });
    Pet {
        mastered: u32::try_from(how_many).unwrap_or(u32::MAX),
        tentacles: tentacles.take(MOST_TENTACLES).collect(),
        next: next(&newest_first, to_practice),
    }
}

fn next(newest_first: &[&ConceptLevel], to_practice: &[String]) -> Option<NextTentacle> {
    let with_an_item: HashSet<Key> = to_practice.iter().map(|name| Key::of(name)).collect();
    let can_be_next = newest_first.iter().filter(|own| {
        (CAN_BE_NEXT_FROM..HIGHEST).contains(&own.level) && !own.keys.is_disjoint(&with_an_item)
    });
    let nearest = can_be_next.min_by_key(|own| Reverse(own.level))?;
    Some(NextTentacle {
        concept: nearest.name.clone(),
        levels_to_go: HIGHEST - nearest.level,
    })
}

#[cfg(test)]
mod tests {
    use jiff::tz::TimeZone;
    use time::macros::datetime;

    use super::super::month::Months;
    use super::*;
    use crate::learner::concepts::Concepts;
    use crate::learner::events::{Happened, Outcome};
    use crate::learner::test_events::{Story, sure};

    fn mastered() -> Story {
        let story = Story::starts(datetime!(2026-01-05 09:00 UTC));
        (0..5).fold(story, |story, _| {
            story.next_task().then(sure(Outcome::Right))
        })
    }

    fn pet_after(mut story: Story, now: &str) -> Pet {
        for own in &mut story.events {
            own.event.concepts = vec!["retries".to_string()];
        }
        let lines: Vec<&Happened> = story.events.iter().collect();
        let months = Months::at(now.parse().unwrap(), &TimeZone::UTC).unwrap();
        let levels = ConceptLevel::of_each(&Concepts::default(), &lines, &months);
        of(&levels, &["Retries".to_string()])
    }

    fn is_pale(pet: &Pet) -> Vec<bool> {
        pet.tentacles.iter().map(|own| own.check_is_due).collect()
    }

    #[test]
    fn a_tentacle_gets_paler_and_only_a_wrong_answer_takes_it() {
        let soon = "2026-01-10T09:00:00Z";
        let a_year_later = "2027-01-10T09:00:00Z";
        assert_eq!(is_pale(&pet_after(mastered(), soon)), [false]);
        assert_eq!(is_pale(&pet_after(mastered(), a_year_later)), [true]);
        assert_eq!(is_pale(&pet_after(mastered().skip("debt"), soon)), [false]);
        assert_eq!(is_pale(&pet_after(mastered().gap(), soon)), [true]);
        let wrong = pet_after(mastered().next_task().then(sure(Outcome::Wrong)), soon);
        assert!(wrong.tentacles.is_empty());
        let next = wrong.next.unwrap();
        assert_eq!((next.concept.as_str(), next.levels_to_go), ("retries", 1));
    }

    fn at_level(name: &str, level: u8) -> ConceptLevel {
        ConceptLevel {
            name: name.to_string(),
            keys: HashSet::from([Key::of(name)]),
            level,
            level_before: 0,
            last_proven: None,
            check_is_due: false,
        }
    }

    #[test]
    fn the_next_one_is_the_nearest_that_has_a_practice_item() {
        let levels = [
            at_level("low", 2),
            at_level("far", 3),
            at_level("near", 4),
            at_level("no item", 4),
        ];
        let with = |names: &[&str]| {
            let names: Vec<String> = names.iter().map(ToString::to_string).collect();
            of(&levels, &names).next.map(|own| own.concept)
        };
        assert_eq!(with(&["low", "far", "near"]).as_deref(), Some("near"));
        assert_eq!(with(&["low", "far"]).as_deref(), Some("far"));
        assert_eq!(with(&["low"]), None);
    }

    #[test]
    fn it_never_has_more_than_eight() {
        let levels: Vec<_> = (0..9).map(|at| at_level(&at.to_string(), 5)).collect();
        let pet = of(&levels, &[]);
        assert_eq!((pet.tentacles.len(), pet.mastered), (8, 9));
    }
}
