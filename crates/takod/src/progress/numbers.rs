use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use tako_protocol::learner::Question;
use tako_protocol::progress::{
    LearningTime, MostAnswers, PracticedItems, Predictions, ProvenConcepts, Shipped,
};
use tako_protocol::storage::RepoId;

use super::Practiced;
use super::levels::ConceptLevel;
use super::month::{Month, Months};
use crate::learner::KNOWN_FROM;
use crate::learner::events::{Happened, OneTask, Outcome, What};
use crate::learner::results::{share_of, with_enough_answers};
use crate::pull_requests::merged_log::Merged;

pub fn shipped(merged: &[Merged], months: &Months) -> Shipped {
    let this_month = merged.iter().filter(|own| months.has(own.line.at));
    let (urls, repos): (HashSet<&str>, HashSet<&RepoId>) = this_month
        .map(|own| (own.line.url.as_str(), &own.repo))
        .unzip();
    Shipped {
        pull_requests: count(urls.len()),
        repos: count(repos.len()),
    }
}

pub fn predictions(lines: &[&Happened], months: &Months) -> Predictions {
    let guesses = guesses_once_per_task(lines);
    let share = |month| {
        let own = guesses
            .iter()
            .filter(|(happened, _)| months.of(happened.at) == Some(month));
        with_enough_answers(share_of(own.map(|(_, outcome)| *outcome)))
    };
    Predictions {
        this_month: share(Month::This),
        last_month: share(Month::Last),
    }
}

fn guesses_once_per_task<'a>(lines: &[&'a Happened]) -> Vec<(&'a Happened, Outcome)> {
    let mut counted: HashSet<OneTask> = HashSet::new();
    let mut guesses = Vec::new();
    for happened in lines {
        let guess = happened
            .answer()
            .filter(|answer| answer.question == Question::Guess);
        let is_another = |task| counted.insert(task);
        if let Some(guess) = guess
            && happened.event.of_task().is_none_or(is_another)
        {
            guesses.push((*happened, guess.outcome));
        }
    }
    guesses
}

pub fn proven(levels: &[ConceptLevel]) -> ProvenConcepts {
    let proven = levels.iter().filter(|own| own.level >= KNOWN_FROM);
    let new = proven.clone().filter(|own| own.level_before < KNOWN_FROM);
    ProvenConcepts {
        proven: count(proven.count()),
        new: count(new.count()),
    }
}

pub fn practice(practiced: &[Practiced], months: &Months) -> PracticedItems {
    let this_month = practiced.iter().filter(|own| months.has(own.review.at));
    let items: HashSet<_> = this_month
        .clone()
        .map(|own| (&own.repo, &own.review.item))
        .collect();
    PracticedItems {
        items: count(items.len()),
        most: most(this_month.filter_map(|own| own.review.arms_worked)),
    }
}

fn most(arms_worked: impl Iterator<Item = bool>) -> Option<MostAnswers> {
    let (while_arms_worked, with_none): (Vec<bool>, Vec<bool>) =
        arms_worked.partition(|worked| *worked);
    match while_arms_worked.len().cmp(&with_none.len()) {
        Ordering::Greater => Some(MostAnswers::WhileArmsWorked),
        Ordering::Less => Some(MostAnswers::WithNoArmWorking),
        Ordering::Equal => None,
    }
}

pub fn learning_time(lines: &[&Happened], months: &Months) -> LearningTime {
    let mut time = LearningTime::default();
    let mut in_tasks: HashMap<(OneTask, Question), u64> = HashMap::new();
    let this_month = lines
        .iter()
        .filter(|happened| months.of(happened.at) == Some(Month::This));
    for happened in this_month {
        let Some((question, seconds)) = time_of(&happened.event.what) else {
            continue;
        };
        match happened.event.of_task() {
            Some(task) => {
                let own = in_tasks.entry((task, question)).or_default();
                *own = seconds.max(*own);
            }
            None => time.seconds_in_practice += seconds,
        }
    }
    time.seconds_in_tasks = in_tasks.values().sum();
    time
}

fn time_of(what: &What) -> Option<(Question, u64)> {
    let (question, seconds) = match what {
        What::Answered(answer) => (answer.question, answer.seconds),
        What::Gap {
            question, seconds, ..
        } => (*question, *seconds),
        What::Skipped {
            question,
            seconds: Some(seconds),
            ..
        } => (*question, *seconds),
        _ => return None,
    };
    Some((question, u64::from(seconds)))
}

fn count(things: usize) -> u32 {
    u32::try_from(things).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use jiff::tz::TimeZone;
    use time::OffsetDateTime;
    use time::macros::datetime;

    use super::*;
    use crate::learner::test_events::{Story, sure};
    use crate::practice::{Rating, Review};
    use crate::pull_requests::merged_log::Line;

    const START: OffsetDateTime = datetime!(2026-12-05 09:00 UTC);

    fn months() -> Months {
        let now = "2026-12-20T12:00:00Z".parse().unwrap();
        Months::at(now, &TimeZone::UTC).unwrap()
    }

    fn guesses(story: Story, outcome: Outcome, times: usize) -> Story {
        (0..times).fold(story, |story, _| story.next_task().then(sure(outcome)))
    }

    fn all(story: &Story) -> Vec<&Happened> {
        story.events.iter().collect()
    }

    fn repo(name: &str) -> RepoId {
        RepoId(format!("github.com/acme/{name}"))
    }

    #[test]
    fn close_is_half_and_a_guess_about_two_repos_counts_once() {
        let story = guesses(Story::starts(START), Outcome::Right, 3);
        let story = guesses(story, Outcome::Close, 1);
        let story = guesses(story, Outcome::Wrong, 1);
        let once = predictions(&all(&story), &months()).this_month;
        assert_eq!((once.answers, once.percent), (5, Some(70)));
        let twice: Vec<&Happened> = story.events.iter().flat_map(|own| [own, own]).collect();
        assert_eq!(predictions(&twice, &months()).this_month, once);
    }

    #[test]
    fn four_guesses_and_a_gap_give_no_percentage() {
        let story = guesses(Story::starts(START), Outcome::Right, 4).gap();
        let share = predictions(&all(&story), &months()).this_month;
        assert_eq!((share.answers, share.percent), (4, None));
    }

    #[test]
    fn two_sessions_with_one_name_are_two_guesses() {
        let story = Story::starts(START)
            .then(sure(Outcome::Right))
            .made_again()
            .then(sure(Outcome::Right));
        assert_eq!(predictions(&all(&story), &months()).this_month.answers, 2);
    }

    #[test]
    fn a_guess_counts_in_its_own_month() {
        let november = Story::starts(START).after_days(-20);
        let story = guesses(november, Outcome::Wrong, 5).after_days(20);
        let story = guesses(story, Outcome::Right, 5);
        let both = predictions(&all(&story), &months());
        let percents = (both.last_month.percent, both.this_month.percent);
        assert_eq!(percents, (Some(0), Some(100)));
    }

    #[test]
    fn a_pull_request_counts_once_and_only_this_month() {
        let merged = |name: &str, number: u32, at: &str| Merged {
            repo: repo(name),
            line: Line {
                at: at.parse().unwrap(),
                url: format!("https://github.com/acme/{name}/pull/{number}"),
            },
        };
        let all = [
            merged("api", 1, "2026-12-02T10:00:00Z"),
            merged("api", 1, "2026-12-02T10:00:00Z"),
            merged("web", 2, "2026-12-03T10:00:00Z"),
            merged("cli", 3, "2026-11-30T10:00:00Z"),
        ];
        let shipped = shipped(&all, &months());
        assert_eq!((shipped.pull_requests, shipped.repos), (2, 2));
    }

    #[test]
    fn the_same_item_twice_is_one_and_unknown_answers_dont_say_when() {
        let practiced = |name: &str, arms_worked| Practiced {
            repo: Some(repo(name)),
            review: Review {
                at: "2026-12-10T10:00:00Z".parse().unwrap(),
                item: "why-a-key".to_string(),
                rating: Rating::Good,
                seconds: 4,
                arms_worked,
                asked_in: None,
            },
        };
        let same = [practiced("api", Some(true)), practiced("api", None)];
        let once = practice(&same, &months());
        assert_eq!(
            (once.items, once.most),
            (1, Some(MostAnswers::WhileArmsWorked))
        );
        let half = [practiced("api", Some(true)), practiced("web", Some(false))];
        let half = practice(&half, &months());
        assert_eq!((half.items, half.most), (2, None));
        assert_eq!(practice(&[], &months()).most, None);
        let with_no_arm = [practiced("api", Some(false))];
        let alone = practice(&with_no_arm, &months()).most;
        assert_eq!(alone, Some(MostAnswers::WithNoArmWorking));
    }

    #[test]
    fn a_question_in_two_logs_takes_its_time_once() {
        let in_a_task = Story::starts(START).then(sure(Outcome::Right));
        let own = in_a_task.with_no_task().then(sure(Outcome::Right));
        let lines = [&own.events[0], &own.events[0], &own.events[1]];
        let time = learning_time(&lines, &months());
        assert_eq!((time.seconds_in_tasks, time.seconds_in_practice), (12, 12));
    }

    #[test]
    fn a_concept_is_new_when_it_was_lower_as_the_month_began() {
        let level = |level_before, level| ConceptLevel {
            name: "retries".to_string(),
            keys: HashSet::new(),
            level,
            level_before,
            last_proven: None,
            check_is_due: false,
        };
        let proven = proven(&[level(4, 5), level(3, 4), level(5, 3), level(0, 3)]);
        assert_eq!((proven.proven, proven.new), (2, 1));
    }
}
