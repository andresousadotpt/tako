use std::collections::{HashMap, VecDeque};

use tako_protocol::learner::Question;

use crate::daemon::Daemon;
use crate::learner::events::{Happened, OneTask, Outcome, What};
use crate::loops::record::TaskRun;

const ANSWERS_SEEN: usize = 10;
const TOO_MANY_SKIPS: usize = 6;
const ANSWERS_THAT_GO_BACK: usize = 3;
const LEFT_OUT_BETWEEN_TWO: usize = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    Usual,
    Easier,
    NotThisTime,
}

pub fn of_the_next(daemon: &Daemon, run: &TaskRun, question: Question) -> Form {
    let file = daemon.session_file(&run.session).ok();
    let this_task = file.as_ref().map(|file| OneTask {
        session: file.of_session(),
        task: &run.task,
    });
    let is_of_this_task =
        |happened: &Happened| this_task.is_some() && happened.event.of_task() == this_task;
    daemon.learner().every_line(|lines| {
        let earlier = lines.iter().copied().filter(|own| !is_of_this_task(own));
        form_of(question, earlier)
    })
}

pub fn leaves_out_this_flash_round(daemon: &Daemon) -> bool {
    daemon.learner().every_line(|lines| {
        form_of(Question::FlashRound, lines.iter().copied()) == Form::NotThisTime
    })
}

fn form_of<'a>(question: Question, lines: impl Iterator<Item = &'a Happened>) -> Form {
    let mut friction = Friction::default();
    for turn in turns(question, lines) {
        friction.take(question, turn);
    }
    friction.form()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Turn {
    Skipped,
    LeftOut,
    Answered(Outcome),
}

impl Turn {
    fn of(question: Question, what: &What) -> Option<Turn> {
        match what {
            What::Answered(answer) if answer.question == question => {
                Some(Turn::Answered(answer.outcome))
            }
            What::NotAsked { question: own } if *own == question => Some(Turn::LeftOut),
            What::Gap { question: own, .. } | What::Skipped { question: own, .. }
                if *own == question =>
            {
                Some(Turn::Skipped)
            }
            _ => None,
        }
    }

    fn and(self, later: Turn) -> Turn {
        match (self, later) {
            (answered @ Turn::Answered(_), _) | (_, answered @ Turn::Answered(_)) => answered,
            (Turn::LeftOut, _) | (_, Turn::LeftOut) => Turn::LeftOut,
            (Turn::Skipped, Turn::Skipped) => Turn::Skipped,
        }
    }
}

fn turns<'a>(question: Question, lines: impl Iterator<Item = &'a Happened>) -> Vec<Turn> {
    let mut turns: Vec<Turn> = Vec::new();
    let mut of_tasks: HashMap<OneTask, usize> = HashMap::new();
    for happened in lines {
        let Some(turn) = Turn::of(question, &happened.event.what) else {
            continue;
        };
        let Some(task) = happened.event.of_task() else {
            turns.push(turn);
            continue;
        };
        match of_tasks.get(&task) {
            Some(&at) => turns[at] = turns[at].and(turn),
            None => {
                of_tasks.insert(task, turns.len());
                turns.push(turn);
            }
        }
    }
    turns
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Asks {
    #[default]
    AsUsual,
    Easier,
    EveryThird,
}

#[derive(Debug, Clone, Copy, Default)]
struct ShareRight {
    halves: usize,
    answers: usize,
}

impl ShareRight {
    fn went_up_from(self, before: ShareRight) -> bool {
        self.halves * before.answers.max(1) > before.halves * self.answers.max(1)
    }
}

#[derive(Debug, Default)]
struct Friction {
    asks: Asks,
    seen: VecDeque<Option<Outcome>>,
    answered_in_a_row: usize,
    left_out: usize,
    share_before: ShareRight,
}

impl Friction {
    fn take(&mut self, question: Question, turn: Turn) {
        let outcome = match turn {
            Turn::LeftOut => {
                self.left_out += 1;
                return;
            }
            Turn::Skipped => None,
            Turn::Answered(outcome) => Some(outcome),
        };
        self.left_out = 0;
        self.answered_in_a_row = outcome.map_or(0, |_| self.answered_in_a_row + 1);
        self.seen.push_back(outcome);
        if self.seen.len() > ANSWERS_SEEN {
            self.seen.pop_front();
        }
        if let Some(next) = self.next(question) {
            *self = Friction {
                asks: next,
                share_before: match self.asks {
                    Asks::AsUsual => self.share_right(),
                    Asks::Easier | Asks::EveryThird => self.share_before,
                },
                ..Friction::default()
            };
        }
    }

    fn next(&self, question: Question) -> Option<Asks> {
        let answers_again = self.answered_in_a_row >= ANSWERS_THAT_GO_BACK;
        let skips = self.seen.iter().filter(|own| own.is_none()).count();
        let skips_a_lot = skips >= TOO_MANY_SKIPS;
        match self.asks {
            Asks::AsUsual if question == Question::FlashRound => {
                skips_a_lot.then_some(Asks::EveryThird)
            }
            Asks::AsUsual => skips_a_lot.then_some(Asks::Easier),
            Asks::Easier if answers_again => Some(Asks::AsUsual),
            Asks::Easier => {
                let helps_less = question != Question::ExplainBack
                    && !self.share_right().went_up_from(self.share_before);
                (skips_a_lot && helps_less).then_some(Asks::EveryThird)
            }
            Asks::EveryThird if question == Question::FlashRound => {
                answers_again.then_some(Asks::AsUsual)
            }
            Asks::EveryThird => answers_again.then_some(Asks::Easier),
        }
    }

    fn share_right(&self) -> ShareRight {
        let mut share = ShareRight::default();
        for outcome in self.seen.iter().flatten() {
            share.answers += 1;
            share.halves += match outcome {
                Outcome::Right => 2,
                Outcome::Close => 1,
                Outcome::Wrong => 0,
            };
        }
        share
    }

    fn form(&self) -> Form {
        match self.asks {
            Asks::AsUsual => Form::Usual,
            Asks::Easier => Form::Easier,
            Asks::EveryThird if self.left_out >= LEFT_OUT_BETWEEN_TWO => Form::Easier,
            Asks::EveryThird => Form::NotThisTime,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use tako_protocol::learner::Ability;
    use time::macros::datetime;

    use super::*;
    use crate::learner::events::{self, Answer, EVENTS_FILE};
    use crate::learner::test_events::Story;

    fn story() -> Story {
        Story::starts(datetime!(2026-01-05 09:00 UTC))
    }

    fn answered(question: Question, outcome: Outcome) -> What {
        What::Answered(Answer {
            question,
            ability: Ability::Understanding,
            outcome,
            confidence: None,
            seconds: 5,
        })
    }

    fn skipped(question: Question) -> What {
        let debt = Some("debt".to_string());
        What::Skipped {
            question,
            debt,
            how: None,
            seconds: None,
        }
    }

    fn times(story: Story, what: &What, times: usize) -> Story {
        (0..times).fold(story, |story, _| story.next_task().then(what.clone()))
    }

    fn skips(story: Story, count: usize) -> Story {
        times(story, &skipped(Question::Guess), count)
    }

    fn right(story: Story, count: usize) -> Story {
        times(story, &answered(Question::Guess, Outcome::Right), count)
    }

    fn wrong(story: Story, count: usize) -> Story {
        times(story, &answered(Question::Guess, Outcome::Wrong), count)
    }

    fn left_out(story: Story) -> Story {
        let question = Question::Guess;
        times(story, &What::NotAsked { question }, 1)
    }

    fn form(story: &Story) -> Form {
        form_of(Question::Guess, story.events.iter())
    }

    #[test]
    fn six_skips_of_the_last_ten_make_it_easier() {
        assert_eq!(form(&story()), Form::Usual);
        assert_eq!(form(&skips(story(), 5)), Form::Usual);
        assert_eq!(form(&skips(story(), 6)), Form::Easier);
        assert_eq!(form(&skips(right(story(), 4), 5)), Form::Usual);
        assert_eq!(form(&skips(right(story(), 4), 6)), Form::Easier);
        let mixed = right(skips(right(skips(story(), 3), 3), 2), 2);
        assert_eq!(form(&mixed), Form::Usual);
        assert_eq!(form(&skips(mixed.clone(), 1)), Form::Usual);
        assert_eq!(form(&skips(mixed, 4)), Form::Easier);
        assert_eq!(form(&skips(right(story(), 10), 6)), Form::Easier);
    }

    #[test]
    fn a_gap_is_a_skip_and_other_questions_dont_count() {
        let gaps = (0..6).fold(story(), |story, _| story.next_task().gap());
        assert_eq!(form(&gaps), Form::Easier);
        let others = times(story(), &skipped(Question::Blank), 9);
        let others = times(others, &skipped(Question::Hypothesis), 9);
        assert_eq!(form(&others), Form::Usual);
    }

    #[test]
    fn the_count_starts_again_when_the_form_changes() {
        let easier = skips(story(), 6);
        let almost = skips(easier.clone(), 5);
        assert_eq!(form(&almost), Form::Easier);
        assert_eq!(form(&skips(almost, 1)), Form::NotThisTime);
        let back = right(skips(easier, 5), 3);
        assert_eq!(form(&back), Form::Usual);
        assert_eq!(form(&skips(back.clone(), 5)), Form::Usual);
        assert_eq!(form(&skips(back, 6)), Form::Easier);
    }

    #[test]
    fn three_answers_in_a_row_go_back_one_form() {
        let rarely = skips(story(), 12);
        assert_eq!(form(&rarely), Form::NotThisTime);
        let two = right(rarely.clone(), 2);
        assert_eq!(form(&two), Form::NotThisTime);
        let easier = wrong(two, 1);
        assert_eq!(form(&easier), Form::Easier);
        assert_eq!(form(&right(easier.clone(), 2)), Form::Easier);
        assert_eq!(form(&right(easier, 3)), Form::Usual);
        let broken = right(skips(right(rarely, 2), 1), 2);
        assert_eq!(form(&broken), Form::NotThisTime);
    }

    #[test]
    fn a_share_right_that_went_up_keeps_the_easier_form() {
        let easier = skips(wrong(story(), 1), 6);
        let better = skips(right(easier.clone(), 1), 6);
        assert_eq!(form(&better), Form::Easier);
        let no_better = skips(wrong(easier, 1), 6);
        assert_eq!(form(&no_better), Form::NotThisTime);
        let good_before = skips(right(story(), 2), 6);
        let close = answered(Question::Guess, Outcome::Close);
        let worse = skips(times(good_before, &close, 1), 6);
        assert_eq!(form(&worse), Form::NotThisTime);
    }

    #[test]
    fn then_tako_asks_every_third_time() {
        let rarely = skips(story(), 12);
        assert_eq!(form(&rarely), Form::NotThisTime);
        let one = left_out(rarely);
        assert_eq!(form(&one), Form::NotThisTime);
        let two = left_out(one);
        assert_eq!(form(&two), Form::Easier);
        let asked = skips(two, 1);
        assert_eq!(form(&asked), Form::NotThisTime);
        let again = left_out(left_out(asked));
        assert_eq!(form(&again), Form::Easier);
        let answering = right(left_out(left_out(right(again, 1))), 2);
        assert_eq!(form(&answering), Form::Easier);
    }

    #[test]
    fn the_explain_back_never_gets_rarer() {
        let question = Question::ExplainBack;
        let many = times(story(), &skipped(question), 40);
        assert_eq!(form_of(question, many.events.iter()), Form::Easier);
    }

    #[test]
    fn a_flash_round_has_no_easier_form() {
        let question = Question::FlashRound;
        let form = |story: &Story| form_of(question, story.events.iter());
        let five = times(story(), &skipped(question), 5);
        assert_eq!(form(&five), Form::Usual);
        let rarely = times(five, &skipped(question), 1);
        assert_eq!(form(&rarely), Form::NotThisTime);
        let left_out = times(rarely.clone(), &What::NotAsked { question }, 2);
        assert_ne!(form(&left_out), Form::NotThisTime);
        let miss = answered(question, Outcome::Wrong);
        let two = times(rarely, &miss, 2);
        assert_eq!(form(&two), Form::NotThisTime);
        assert_eq!(form(&times(two, &miss, 1)), Form::Usual);
    }

    #[test]
    fn one_task_counts_once() {
        let question = Question::ExplainBack;
        let gap_then_go_on = (0..6).fold(story(), |story, _| {
            story
                .next_task()
                .then(answered(question, Outcome::Wrong))
                .then(skipped(question))
        });
        let lines = gap_then_go_on.events.iter();
        assert_eq!(form_of(question, lines), Form::Usual);
        let two_repos = (0..5).fold(story(), |story, _| {
            story
                .next_task()
                .then(skipped(Question::Guess))
                .then(skipped(Question::Guess))
        });
        assert_eq!(form(&two_repos), Form::Usual);
        let nobody_asked = (0..6).fold(story(), |story, _| {
            let question = Question::Guess;
            story
                .next_task()
                .then(skipped(question))
                .then(What::NotAsked { question })
        });
        assert_eq!(form(&nobody_asked), Form::Usual);
    }

    #[test]
    fn a_broken_line_in_the_log_is_left_out() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join(EVENTS_FILE);
        let skipped = skips(story(), 6);
        let mut lines: Vec<String> = skipped
            .events
            .iter()
            .map(|own| serde_json::to_string(&own.event).unwrap())
            .collect();
        lines.insert(3, "{\"at\":\"2026-01-05T".to_string());
        fs::write(&path, lines.join("\n") + "\n").unwrap();
        assert_eq!(
            form_of(Question::Guess, events::read(&path).iter()),
            Form::Easier
        );
    }
}
