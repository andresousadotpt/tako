use std::collections::{HashMap, HashSet};

use tako_protocol::task::Confidence;
use time::{Date, Duration, OffsetDateTime};

use super::events::{Answer, Happened, OneTask, Outcome, What};

pub const HIGHEST: u8 = 5;
pub const KNOWN_FROM: u8 = 4;
const A_LUCKY_GUESS_REACHES: u8 = 2;
const CLOSE_REACHES: u8 = 3;
const WRITING_REACHES: u8 = 3;
const LINES_THAT_COUNT: u32 = 10;
const FIRST_WAIT: Duration = Duration::days(90);
const LONGEST_WAIT: Duration = Duration::days(365);
const WAIT_AFTER_YOU_SAY_SO: Duration = Duration::days(30);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Standing {
    pub level: u8,
    pub last_proven: Option<OffsetDateTime>,
    pub next_check: Option<OffsetDateTime>,
}

impl Standing {
    pub fn of(events: &[&Happened]) -> Standing {
        let steps = one_step_per_task(events);
        let taken_back = events
            .iter()
            .rposition(|own| own.event.what == What::YouKnow { undo: true });
        let mut rating = Rating::default();
        for (index, happened) in events.iter().enumerate() {
            let is_taken_back = taken_back.is_some_and(|undone| index <= undone);
            rating.count(happened, steps.contains(&index), is_taken_back);
        }
        rating.standing()
    }

    pub fn check_is_due(&self, now: OffsetDateTime) -> bool {
        self.next_check.is_some_and(|check| check <= now)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum SameTask<'a> {
    Task(OneTask<'a>),
    Day(Date),
}

fn same_task(happened: &Happened) -> SameTask<'_> {
    let task = happened.event.of_task();
    task.map_or_else(|| SameTask::Day(happened.at.date()), SameTask::Task)
}

fn one_step_per_task(events: &[&Happened]) -> HashSet<usize> {
    let mut answers: HashMap<SameTask, usize> = HashMap::new();
    let mut writing: HashMap<SameTask, Writing> = HashMap::new();
    for (index, happened) in events.iter().enumerate() {
        match happened.event.what {
            What::Answered(_) => {
                answers.insert(same_task(happened), index);
            }
            What::Wrote { lines } => {
                let own = writing.entry(same_task(happened)).or_default();
                own.add(lines, index);
            }
            _ => {}
        }
    }
    writing.retain(|task, _| !answers.contains_key(task));
    let written_enough = writing.into_values().filter_map(|own| own.enough_at);
    answers.into_values().chain(written_enough).collect()
}

#[derive(Default)]
struct Writing {
    lines: u32,
    enough_at: Option<usize>,
}

impl Writing {
    fn add(&mut self, lines: u32, index: usize) {
        self.lines = self.lines.saturating_add(lines);
        if self.lines >= LINES_THAT_COUNT {
            self.enough_at.get_or_insert(index);
        }
    }
}

struct Rating {
    level: u8,
    last_proven: Option<OffsetDateTime>,
    wait: Duration,
    next_check: Option<OffsetDateTime>,
}

impl Default for Rating {
    fn default() -> Rating {
        Rating {
            level: 0,
            last_proven: None,
            wait: FIRST_WAIT,
            next_check: None,
        }
    }
}

impl Rating {
    fn count(&mut self, happened: &Happened, is_the_step: bool, is_taken_back: bool) {
        match &happened.event.what {
            What::Answered(answer) => {
                if is_the_step {
                    self.step(answer);
                }
                if proves_it(answer) {
                    self.proven(happened.at);
                }
            }
            What::Wrote { .. } if is_the_step => self.up_until(WRITING_REACHES),
            What::Read => self.level = self.level.max(1),
            What::YouKnow { undo: false } if !is_taken_back => {
                self.level = self.level.max(KNOWN_FROM);
                self.next_check = Some(happened.at + WAIT_AFTER_YOU_SAY_SO);
            }
            What::Gap { .. } | What::Changed => self.next_check = Some(happened.at),
            _ => {}
        }
    }

    fn step(&mut self, answer: &Answer) {
        match answer.outcome {
            Outcome::Right if is_a_guess(answer) => self.up_until(A_LUCKY_GUESS_REACHES),
            Outcome::Right => self.up_until(HIGHEST),
            Outcome::Close => self.up_until(CLOSE_REACHES),
            Outcome::Wrong => self.level = self.level.saturating_sub(1).max(1),
        }
    }

    fn up_until(&mut self, highest: u8) {
        if self.level < highest {
            self.level += 1;
        }
    }

    fn proven(&mut self, at: OffsetDateTime) {
        let waited = self.last_proven.map(|before| at - before);
        if waited.is_some_and(|waited| waited >= self.wait) {
            self.wait = LONGEST_WAIT.min(self.wait * 2);
        }
        self.last_proven = Some(at);
        self.next_check = Some(at + self.wait);
    }

    fn standing(self) -> Standing {
        Standing {
            level: self.level,
            last_proven: self.last_proven,
            next_check: self.next_check.filter(|_| self.level >= KNOWN_FROM),
        }
    }
}

fn is_a_guess(answer: &Answer) -> bool {
    answer.confidence == Some(Confidence::Guessing)
}

fn proves_it(answer: &Answer) -> bool {
    answer.outcome == Outcome::Right && !is_a_guess(answer)
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;
    use crate::learner::test_events::{Story, answer, sure};

    const START: OffsetDateTime = datetime!(2026-01-05 09:00 UTC);

    fn standing(story: &Story) -> Standing {
        let events: Vec<&Happened> = story.events.iter().collect();
        Standing::of(&events)
    }

    fn level_after(all: &[What]) -> u8 {
        let story = all.iter().fold(Story::starts(START), |story, what| {
            story.next_task().then(what.clone())
        });
        standing(&story).level
    }

    #[test]
    fn each_answer_moves_the_level_one_step() {
        let right = sure(Outcome::Right);
        let close = sure(Outcome::Close);
        let wrong = sure(Outcome::Wrong);
        let lucky = answer(Outcome::Right, Confidence::Guessing);
        let wrote = |lines| What::Wrote { lines };
        let times = |what: &What, times: usize| vec![what.clone(); times];
        for (events, level) in [
            (vec![], 0),
            (times(&right, 3), 3),
            (times(&right, 9), 5),
            (times(&lucky, 9), 2),
            (times(&close, 9), 3),
            (vec![wrong.clone()], 1),
            (vec![right.clone(), right.clone(), wrong.clone()], 1),
            ([times(&right, 5), times(&wrong, 1)].concat(), 4),
            ([times(&right, 4), times(&lucky, 3)].concat(), 4),
            (times(&What::Read, 5), 1),
            ([times(&right, 3), times(&What::Read, 1)].concat(), 3),
            (times(&wrote(9), 5), 0),
            (times(&wrote(10), 5), 3),
            (vec![What::YouKnow { undo: false }], 4),
        ] {
            assert_eq!(level_after(&events), level, "{events:?}");
        }
    }

    #[test]
    fn a_gap_and_a_skip_never_change_the_level() {
        let known = Story::starts(START).then(What::YouKnow { undo: false });
        let gap = known.clone().next_task().gap();
        let skip = known.next_task().skip("debt-1");
        assert_eq!((standing(&gap).level, standing(&skip).level), (4, 4));
    }

    #[test]
    fn a_new_session_with_an_old_name_is_another_task() {
        let once = Story::starts(START).then(sure(Outcome::Right));
        let twice = once.made_again().then(sure(Outcome::Right));
        assert_eq!(standing(&twice).level, 2);
    }

    #[test]
    fn a_task_moves_the_level_once_and_its_last_answer_counts() {
        let story = Story::starts(START).then(sure(Outcome::Right));
        let many = story
            .clone()
            .then(sure(Outcome::Right))
            .then(What::Wrote { lines: 40 });
        assert_eq!(standing(&many).level, 1);
        let both_ways = story
            .next_task()
            .then(sure(Outcome::Right))
            .then(sure(Outcome::Wrong));
        assert_eq!(standing(&both_ways).level, 1);
    }

    #[test]
    fn answers_with_no_task_count_once_a_day() {
        let day = Story::starts(START).with_no_task();
        let one_day = day
            .clone()
            .then(sure(Outcome::Right))
            .then(sure(Outcome::Right));
        let next_day = one_day.clone().after_days(1).then(sure(Outcome::Right));
        assert_eq!(
            (standing(&one_day).level, standing(&next_day).level),
            (1, 2)
        );
    }

    #[test]
    fn small_edits_add_up_within_a_task() {
        let wrote = What::Wrote { lines: 4 };
        let story = Story::starts(START).then(wrote.clone()).then(wrote.clone());
        assert_eq!(standing(&story).level, 0);
        assert_eq!(standing(&story.then(wrote)).level, 1);
    }

    #[test]
    fn taking_i_know_this_back_goes_to_where_you_were() {
        let known = Story::starts(START)
            .then(sure(Outcome::Right))
            .next_task()
            .then(What::YouKnow { undo: false });
        let back = known.clone().then(What::YouKnow { undo: true });
        assert_eq!((standing(&known).level, standing(&back).level), (4, 1));
        assert_eq!(standing(&back).next_check, None);
        let again = back.then(What::YouKnow { undo: false });
        assert_eq!(standing(&again).level, 4);
    }

    fn you_know_it() -> Story {
        (0..4).fold(Story::starts(START), |story, _| {
            story.next_task().then(sure(Outcome::Right))
        })
    }

    fn days_until_the_check(story: &Story) -> i64 {
        (standing(story).next_check.unwrap() - story.now).whole_days()
    }

    #[test]
    fn the_wait_doubles_only_when_you_waited_that_long() {
        let known = you_know_it();
        assert_eq!(days_until_the_check(&known), 90);
        let soon = known.clone().after_days(5).then(sure(Outcome::Right));
        assert_eq!(days_until_the_check(&soon), 90);
        let mut story = known;
        for (after, wait) in [(90, 180), (180, 360), (360, 365), (365, 365)] {
            story = story.after_days(after).next_task();
            assert!(standing(&story).check_is_due(story.now), "{after} days");
            story = story.then(sure(Outcome::Right));
            assert_eq!(days_until_the_check(&story), wait);
        }
    }

    #[test]
    fn your_word_is_checked_after_30_days() {
        let said = Story::starts(START).then(What::YouKnow { undo: false });
        assert_eq!(days_until_the_check(&said), 30);
        assert_eq!(standing(&said).last_proven, None);
        let proven = said.after_days(30).then(sure(Outcome::Right));
        assert_eq!(days_until_the_check(&proven), 90);
    }

    #[test]
    fn a_gap_or_a_rewrite_asks_again_at_once() {
        let known = you_know_it();
        for asks_again in [
            known.clone().next_task().gap(),
            known.clone().next_task().then(What::Changed),
        ] {
            assert!(standing(&asks_again).check_is_due(asks_again.now));
            assert_eq!(standing(&asks_again).level, 4);
            let proven = asks_again.next_task().then(sure(Outcome::Right));
            assert!(!standing(&proven).check_is_due(proven.now));
        }
    }

    #[test]
    fn a_lucky_guess_proves_nothing() {
        let known = you_know_it();
        let lucky = known
            .clone()
            .after_days(20)
            .then(answer(Outcome::Right, Confidence::Guessing));
        assert_eq!(standing(&lucky).last_proven, standing(&known).last_proven);
    }

    #[test]
    fn an_area_you_dont_know_has_no_check() {
        let story = Story::starts(START).then(sure(Outcome::Right));
        assert_eq!(standing(&story).next_check, None);
        assert!(!standing(&story).check_is_due(story.now + Duration::days(400)));
    }

    #[test]
    fn a_level_never_leaves_0_to_5() {
        let mut seed = 7_u32;
        let mut pick = |most: u32| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) % most
        };
        for _ in 0..300 {
            let mut story = Story::starts(START);
            for _ in 0..pick(60) {
                story = match pick(9) {
                    0 => story.then(sure(Outcome::Right)),
                    1 => story.then(sure(Outcome::Close)),
                    2 => story.then(sure(Outcome::Wrong)),
                    3 => story.then(What::Read),
                    4 => story.then(What::Wrote { lines: pick(30) }),
                    5 => story.then(What::YouKnow { undo: pick(2) == 0 }),
                    6 => story.gap(),
                    7 => story.next_task(),
                    _ => story.after_days(i64::from(pick(200))),
                };
            }
            let once = standing(&story);
            assert!(once.level <= HIGHEST);
            assert_eq!(once, standing(&story));
        }
    }
}
