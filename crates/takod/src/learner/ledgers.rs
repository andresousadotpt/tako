use std::collections::{HashMap, HashSet};

use tako_protocol::learner::{HowSkipped, Question, TaskShare};
use time::{Duration, OffsetDateTime};

use super::events::{Event, Happened, OneTask, ShippedBy, What};

const DELEGATION_COUNTS: Duration = Duration::days(90);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unseen<'a> {
    pub times: u32,
    pub since: OffsetDateTime,
    pub newest: &'a Event,
}

impl Unseen<'_> {
    pub fn learning_was_off(&self) -> bool {
        matches!(self.newest.what, What::Shipped { learning_off, .. } if learning_off)
    }
}

pub fn unseen<'a>(events: &[&'a Happened]) -> Option<Unseen<'a>> {
    let mut open: Vec<&Happened> = Vec::new();
    for (index, happened) in events.iter().enumerate() {
        match happened.event.what {
            What::Shipped { by, .. } => {
                let you_saw_it = by == ShippedBy::PullRequest
                    && events[..index]
                        .iter()
                        .any(|before| you_did_it(before) && is_the_same_session(before, happened));
                if you_saw_it {
                    open.clear();
                } else {
                    open.push(happened);
                }
            }
            _ if you_did_it(happened) => open.clear(),
            _ => {}
        }
    }
    Some(Unseen {
        times: u32::try_from(open.len()).unwrap_or(u32::MAX),
        since: open.first()?.at,
        newest: &open.last()?.event,
    })
}

fn you_did_it(happened: &Happened) -> bool {
    matches!(
        happened.event.what,
        What::Answered(_) | What::Read | What::Wrote { .. } | What::YouKnow { undo: false }
    )
}

fn is_the_same_session(one: &Happened, other: &Happened) -> bool {
    one.event.session.is_some() && one.event.of_session() == other.event.of_session()
}

pub struct Skip<'a> {
    pub debt: &'a str,
    pub question: Question,
    pub how: Option<HowSkipped>,
    pub happened: &'a Happened,
}

fn skip_of(happened: &Happened) -> Option<Skip<'_>> {
    match &happened.event.what {
        What::Skipped {
            question,
            debt: Some(debt),
            how,
            ..
        } => Some(Skip {
            debt,
            question: *question,
            how: *how,
            happened,
        }),
        _ => None,
    }
}

pub fn open_skips<'a>(events: &[&'a Happened]) -> Vec<Skip<'a>> {
    let cleared: HashSet<&str> = events
        .iter()
        .filter_map(|happened| match &happened.event.what {
            What::Cleared { debt } => Some(debt.as_str()),
            _ => None,
        })
        .collect();
    let skips = events.iter().filter_map(|happened| skip_of(happened));
    skips.filter(|skip| !cleared.contains(skip.debt)).collect()
}

pub fn tasks_you_took_part_in(events: &[&Happened], now: OffsetDateTime) -> TaskShare {
    let mut tasks: HashMap<OneTask, bool> = HashMap::new();
    let start = now - DELEGATION_COUNTS;
    for happened in events.iter().filter(|happened| happened.at >= start) {
        let Some(task) = happened.event.of_task() else {
            continue;
        };
        let took_part = matches!(happened.event.what, What::Answered(_) | What::Wrote { .. });
        *tasks.entry(task).or_default() |= took_part;
    }
    let yours = tasks.values().filter(|took_part| **took_part).count();
    let percent = (yours * 100).checked_div(tasks.len());
    TaskShare {
        tasks: u32::try_from(tasks.len()).unwrap_or(u32::MAX),
        percent: percent.and_then(|percent| u8::try_from(percent).ok()),
    }
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;
    use crate::learner::events::Outcome;
    use crate::learner::test_events::{Story, sure};

    const START: OffsetDateTime = datetime!(2026-01-05 09:00 UTC);

    fn shipped(by: ShippedBy) -> What {
        What::Shipped {
            lines: 12,
            by,
            learning_off: false,
            arm: None,
        }
    }

    fn all(story: &Story) -> Vec<&Happened> {
        story.events.iter().collect()
    }

    fn times(story: &Story) -> Option<u32> {
        unseen(&all(story)).map(|unseen| unseen.times)
    }

    #[test]
    fn code_you_shipped_and_never_saw_is_a_black_box() {
        for by in [ShippedBy::PullRequest, ShippedBy::YourFolder] {
            let once = Story::starts(START).then(shipped(by));
            assert_eq!(times(&once), Some(1));
            let twice = once.next_task().then(shipped(by));
            let open = unseen(&all(&twice)).unwrap();
            assert_eq!((open.times, open.since), (2, START));
        }
    }

    #[test]
    fn a_gap_or_a_skip_leaves_it_a_black_box() {
        let story = Story::starts(START).then(shipped(ShippedBy::PullRequest));
        assert_eq!(times(&story.clone().gap()), Some(1));
        assert_eq!(times(&story.skip("debt-1")), Some(1));
    }

    #[test]
    fn anything_you_do_later_opens_the_box() {
        for yours in [
            What::Read,
            What::Wrote { lines: 1 },
            What::YouKnow { undo: false },
            sure(Outcome::Wrong),
        ] {
            let story = Story::starts(START)
                .then(shipped(ShippedBy::PullRequest))
                .next_session()
                .then(yours);
            assert_eq!(times(&story), None);
        }
    }

    #[test]
    fn reading_the_diff_before_the_pull_request_counts() {
        let read = Story::starts(START).then(What::Read);
        let shipped_it = |story: Story, by| times(&story.then(shipped(by)));
        assert_eq!(shipped_it(read.clone(), ShippedBy::PullRequest), None);
        assert_eq!(shipped_it(read.clone(), ShippedBy::YourFolder), Some(1));
        let in_another = read.next_session();
        assert_eq!(shipped_it(in_another, ShippedBy::PullRequest), Some(1));
        let with_its_name = Story::starts(START).then(What::Read).made_again();
        assert_eq!(shipped_it(with_its_name, ShippedBy::PullRequest), Some(1));
    }

    #[test]
    fn a_skip_is_a_debt_until_you_clear_it() {
        let story = Story::starts(START).skip("debt-1").skip("debt-2");
        let cleared = story.then(What::Cleared {
            debt: "debt-1".to_string(),
        });
        let events = all(&cleared);
        let ids: Vec<_> = open_skips(&events).iter().map(|own| own.debt).collect();
        assert_eq!(ids, ["debt-2"]);
    }

    #[test]
    fn a_task_counts_as_yours_when_you_answered_or_wrote_in_it() {
        let old = Story::starts(START).then(What::Wrote { lines: 3 });
        let story = old
            .after_days(100)
            .next_task()
            .then(sure(Outcome::Wrong))
            .then(shipped(ShippedBy::PullRequest))
            .next_task()
            .then(shipped(ShippedBy::PullRequest))
            .next_task()
            .then(What::Read);
        let share = tasks_you_took_part_in(&all(&story), story.now);
        assert_eq!((share.tasks, share.percent), (3, Some(33)));
        let none = tasks_you_took_part_in(&[], story.now);
        assert_eq!((none.tasks, none.percent), (0, None));
    }
}
