use std::collections::BTreeMap;
use std::io;

use tako_protocol::learner::{Area, LevelChange, ReplayStep, WhyItMoved};
use time::OffsetDateTime;

use super::Learner;
use super::concept_lines::by_concept;
use super::concepts::Concepts;
use super::events::{Happened, Outcome, What};
use super::level::Standing;
use crate::timestamp;

const MOST_STEPS: usize = 200;

struct Steps {
    since: OffsetDateTime,
    by_event: BTreeMap<(OffsetDateTime, String), ReplayStep>,
}

impl Steps {
    fn add(&mut self, area: &Area, events: &[&Happened]) {
        let first = events.partition_point(|own| own.at < self.since);
        for (index, happened) in events.iter().enumerate().skip(first) {
            let Some(why) = why_it_can_move(&happened.event.what) else {
                continue;
            };
            let before = Standing::of(&events[..index]).level;
            let after = Standing::of(&events[..=index]).level;
            if before == after {
                continue;
            }
            let key = (happened.at, format!("{why:?}"));
            let step = self.by_event.entry(key).or_insert_with(|| ReplayStep {
                at: timestamp::of(happened.at),
                why,
                moved: Vec::new(),
            });
            step.moved.push(LevelChange {
                area: area.clone(),
                before,
                after,
            });
        }
    }
}

fn why_it_can_move(what: &What) -> Option<WhyItMoved> {
    match what {
        What::Answered(answer) => Some(WhyItMoved::Answered {
            question: answer.question,
            was_right: answer.outcome != Outcome::Wrong,
        }),
        What::Read => Some(WhyItMoved::Read),
        What::Wrote { .. } => Some(WhyItMoved::Wrote),
        What::YouKnow { undo: false } => Some(WhyItMoved::YouKnow),
        What::YouKnow { undo: true } => Some(WhyItMoved::TookItBack),
        _ => None,
    }
}

impl Learner {
    pub fn replay(&self, since: OffsetDateTime) -> io::Result<Vec<ReplayStep>> {
        let concepts = Concepts::read(&self.home)?;
        let logs = self.logs();
        let mut steps = Steps {
            since,
            by_event: BTreeMap::new(),
        };
        for own in by_concept(&concepts, &logs.about_concepts()) {
            let area = Area::Concept { name: own.name };
            steps.add(&area, &own.lines);
        }
        for (repo, log) in &logs.repos {
            for file in log.files_since(since) {
                let area = Area::Code {
                    repo: repo.clone(),
                    path: file.to_string(),
                };
                steps.add(&area, &log.of_file(file));
            }
        }
        let mut steps: Vec<ReplayStep> = steps.by_event.into_values().collect();
        let too_many = steps.len().saturating_sub(MOST_STEPS);
        Ok(steps.split_off(too_many))
    }
}

#[cfg(test)]
mod tests {
    use tako_protocol::learner::Question;
    use tako_protocol::storage::RepoId;
    use time::macros::datetime;

    use super::*;
    use crate::learner::test_events::{Story, sure};

    const START: OffsetDateTime = datetime!(2026-01-05 09:00 UTC);

    fn replay(story: &Story, since: OffsetDateTime) -> Vec<ReplayStep> {
        let home = tempfile::tempdir().unwrap();
        let learner = Learner::new(home.path());
        let repo = RepoId("github.com/acme/api".to_string());
        for happened in &story.events {
            let mut event = happened.event.clone();
            event.concepts = vec!["Retries".to_string()];
            learner.append(Some(&repo), event).unwrap();
        }
        learner.replay(since).unwrap()
    }

    #[test]
    fn a_step_shows_what_moved_since_then_and_why() {
        let story = Story::starts(START)
            .in_files(&["a.ts"])
            .then(sure(Outcome::Right))
            .after_days(3)
            .next_task()
            .then(sure(Outcome::Right));
        let steps = replay(&story, START + time::Duration::days(1));
        assert_eq!(steps.len(), 1);
        let why = WhyItMoved::Answered {
            question: Question::Guess,
            was_right: true,
        };
        assert_eq!(steps[0].why, why);
        let moved: Vec<_> = steps[0]
            .moved
            .iter()
            .map(|own| (&own.area, own.before, own.after))
            .collect();
        let concept = Area::Concept {
            name: "Retries".to_string(),
        };
        assert_eq!(moved[0], (&concept, 1, 2));
        assert_eq!(moved.len(), 2);
    }

    #[test]
    fn an_event_that_moves_nothing_is_no_step() {
        let read_twice = Story::starts(START).then(What::Read).then(What::Read);
        assert_eq!(replay(&read_twice, START).len(), 1);
        let shipped = Story::starts(START).then(What::Changed);
        assert!(replay(&shipped, START).is_empty());
    }
}
