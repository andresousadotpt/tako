use std::collections::{BTreeSet, HashMap, HashSet};

use time::OffsetDateTime;

use super::month::Months;
use crate::learner::Standing;
use crate::learner::concepts::{Concepts, Key};
use crate::learner::events::Happened;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConceptLevel {
    pub name: String,
    pub keys: HashSet<Key>,
    pub level: u8,
    pub level_before: u8,
    pub last_proven: Option<OffsetDateTime>,
    pub check_is_due: bool,
}

struct Lines<'a> {
    name: String,
    keys: HashSet<Key>,
    lines: Vec<&'a Happened>,
}

impl Lines<'_> {
    fn named(name: &str, keys: HashSet<Key>) -> Self {
        Lines {
            name: name.to_string(),
            keys,
            lines: Vec::new(),
        }
    }
}

impl ConceptLevel {
    pub fn of_each(concepts: &Concepts, lines: &[&Happened], months: &Months) -> Vec<ConceptLevel> {
        let by_concept = by_concept(concepts, lines).into_iter();
        by_concept
            .map(|own| {
                let before = own
                    .lines
                    .partition_point(|happened| happened.at < months.start);
                let now = Standing::of(&own.lines);
                ConceptLevel {
                    name: own.name,
                    keys: own.keys,
                    level: now.level,
                    level_before: Standing::of(&own.lines[..before]).level,
                    last_proven: now.last_proven,
                    check_is_due: now.check_is_due(months.now),
                }
            })
            .collect()
    }
}

fn by_concept<'a>(concepts: &Concepts, lines: &[&'a Happened]) -> Vec<Lines<'a>> {
    let saved = concepts.concepts.iter();
    let mut found: Vec<Lines> = saved
        .map(|own| Lines::named(&own.name, own.keys()))
        .collect();
    let mut place_of: HashMap<Key, usize> = HashMap::new();
    for (place, own) in found.iter().enumerate() {
        for key in &own.keys {
            place_of.entry(key.clone()).or_insert(place);
        }
    }
    for happened in lines {
        let mut places = BTreeSet::new();
        for name in &happened.event.concepts {
            let key = Key::of(name);
            let place = place_of.entry(key.clone()).or_insert_with(|| {
                found.push(Lines::named(name, HashSet::from([key])));
                found.len() - 1
            });
            places.insert(*place);
        }
        for place in places {
            found[place].lines.push(happened);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use jiff::tz::TimeZone;
    use time::macros::datetime;

    use super::*;
    use crate::learner::concepts::Concept;
    use crate::learner::events::Outcome;
    use crate::learner::test_events::{Story, sure};

    #[test]
    fn a_concept_with_two_names_is_one_and_its_level_before_counts_the_old_lines() {
        let old = Story::starts(datetime!(2026-11-20 09:00 UTC)).then(sure(Outcome::Right));
        let mut story = old.after_days(15).next_task().then(sure(Outcome::Right));
        story.events[0].event.concepts = vec!["retry".to_string(), "Retries".to_string()];
        story.events[1].event.concepts = vec!["Retries".to_string(), "DNS".to_string()];
        let concepts = Concepts {
            concepts: vec![Concept {
                name: "Retries".to_string(),
                about: String::new(),
                other_names: vec!["retry".to_string()],
            }],
        };
        let now = "2026-12-20T12:00:00Z".parse().unwrap();
        let months = Months::at(now, &TimeZone::UTC).unwrap();
        let lines: Vec<&Happened> = story.events.iter().collect();
        let levels = ConceptLevel::of_each(&concepts, &lines, &months);
        let shown: Vec<_> = levels
            .iter()
            .map(|own| (own.name.as_str(), own.level_before, own.level))
            .collect();
        assert_eq!(shown, [("Retries", 1, 2), ("DNS", 0, 1)]);
    }
}
