use tako_protocol::learner::{Ability, AbilityShare, ConfidenceShare, Question, Share, SkillDial};
use tako_protocol::task::Confidence;

use super::events::{Answer, Happened, Outcome, What};
use super::level::KNOWN_FROM;

const ANSWERS_PER_ABILITY: usize = 10;
const ANSWERS_PER_CONFIDENCE: usize = 20;
const ENOUGH_FOR_AN_ABILITY: u32 = 3;
const ENOUGH_FOR_CALIBRATION: u32 = 5;
const CONFIDENCES: [Confidence; 3] = [
    Confidence::Guessing,
    Confidence::FairlySure,
    Confidence::Certain,
];

pub fn abilities(events: &[&Happened]) -> Vec<AbilityShare> {
    let share = |ability| {
        let own = |answer: &&Answer| answer.ability == ability;
        AbilityShare {
            ability,
            right: share_right(events, own, ANSWERS_PER_ABILITY),
        }
    };
    Ability::ALL.into_iter().map(share).collect()
}

pub fn weakest(abilities: &[AbilityShare]) -> Ability {
    let weight = |own: &&AbilityShare| {
        let is_known_enough = says_enough(own);
        let answers = if is_known_enough {
            ENOUGH_FOR_AN_ABILITY
        } else {
            own.right.answers
        };
        (answers, is_known_enough.then_some(own.right.percent))
    };
    let lowest = abilities.iter().min_by_key(weight);
    lowest.map_or(Ability::Understanding, |own| own.ability)
}

pub fn says_enough(own: &AbilityShare) -> bool {
    own.right.answers >= ENOUGH_FOR_AN_ABILITY
}

pub fn calibration(events: &[&Happened]) -> Vec<ConfidenceShare> {
    let share = |confidence| {
        let own = |answer: &&Answer| answer.confidence == Some(confidence);
        ConfidenceShare {
            confidence,
            right: with_enough_answers(share_right(events, own, ANSWERS_PER_CONFIDENCE)),
        }
    };
    CONFIDENCES.into_iter().map(share).collect()
}

fn share_right(events: &[&Happened], own: impl Fn(&&Answer) -> bool, newest: usize) -> Share {
    let answers = events.iter().rev().filter_map(|happened| happened.answer());
    share_of(
        answers
            .filter(own)
            .take(newest)
            .map(|answer| answer.outcome),
    )
}

pub fn with_enough_answers(share: Share) -> Share {
    let is_enough = share.answers >= ENOUGH_FOR_CALIBRATION;
    Share {
        percent: share.percent.filter(|_| is_enough),
        ..share
    }
}

pub fn share_of(outcomes: impl Iterator<Item = Outcome>) -> Share {
    let (mut count, mut halves) = (0_u32, 0_u32);
    for outcome in outcomes {
        count += 1;
        halves += match outcome {
            Outcome::Right => 2,
            Outcome::Close => 1,
            Outcome::Wrong => 0,
        };
    }
    let percent = (halves * 50).checked_div(count);
    Share {
        answers: count,
        percent: percent.and_then(|percent| u8::try_from(percent).ok()),
    }
}

pub fn skill_dial(level: u8, events: &[&Happened]) -> SkillDial {
    if level == 0 || level >= KNOWN_FROM {
        return SkillDial::None;
    }
    let moves = events.iter().filter_map(|happened| blank_move(happened));
    moves.fold(SkillDial::Small, |dial, moved| match moved {
        Moved::Up => bigger(dial),
        Moved::Down => smaller(dial),
    })
}

enum Moved {
    Up,
    Down,
}

fn blank_move(happened: &Happened) -> Option<Moved> {
    match &happened.event.what {
        What::Answered(answer) if answer.question == Question::Blank => {
            Some(if answer.outcome == Outcome::Wrong {
                Moved::Down
            } else {
                Moved::Up
            })
        }
        What::Skipped {
            question: Question::Blank,
            ..
        } => Some(Moved::Down),
        _ => None,
    }
}

fn bigger(dial: SkillDial) -> SkillDial {
    match dial {
        SkillDial::None | SkillDial::Small => SkillDial::Medium,
        SkillDial::Medium | SkillDial::Large => SkillDial::Large,
    }
}

fn smaller(dial: SkillDial) -> SkillDial {
    match dial {
        SkillDial::Large => SkillDial::Medium,
        SkillDial::None | SkillDial::Small | SkillDial::Medium => SkillDial::Small,
    }
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;
    use crate::learner::test_events::{Story, answer};
    use tako_protocol::learner::HowSkipped;

    fn story() -> Story {
        Story::starts(datetime!(2026-01-05 09:00 UTC))
    }

    fn with(ability: Ability, outcome: Outcome) -> What {
        What::Answered(Answer {
            question: Question::Guess,
            ability,
            outcome,
            confidence: None,
            seconds: 5,
        })
    }

    fn all(story: &Story) -> Vec<&Happened> {
        story.events.iter().collect()
    }

    fn right_in(story: &Story, ability: Ability) -> Share {
        let shares = abilities(&all(story));
        shares
            .iter()
            .find(|own| own.ability == ability)
            .unwrap()
            .right
    }

    #[test]
    fn a_wrong_hypothesis_lowers_only_debugging() {
        let before = Ability::ALL.iter().fold(story(), |story, ability| {
            story.then(with(*ability, Outcome::Right))
        });
        let after = before.then(with(Ability::Debugging, Outcome::Wrong));
        let percent = |ability| right_in(&after, ability).percent;
        assert_eq!(percent(Ability::Understanding), Some(100));
        assert_eq!(percent(Ability::Reading), Some(100));
        assert_eq!(percent(Ability::Debugging), Some(50));
    }

    #[test]
    fn only_your_last_10_answers_count_and_close_is_half() {
        let wrong_first = (0..10).fold(story(), |story, _| {
            story.then(with(Ability::Reading, Outcome::Wrong))
        });
        let better = (0..10).fold(wrong_first, |story, _| {
            story.then(with(Ability::Reading, Outcome::Close))
        });
        let share = right_in(&better, Ability::Reading);
        assert_eq!((share.answers, share.percent), (10, Some(50)));
    }

    #[test]
    fn the_weakest_ability_is_one_tako_doesnt_know_yet_or_the_lowest() {
        let answers = |story: Story, ability, outcome, times: usize| {
            (0..times).fold(story, |story, _| story.then(with(ability, outcome)))
        };
        let none = story();
        assert_eq!(weakest(&abilities(&all(&none))), Ability::Understanding);
        let one = answers(none, Ability::Understanding, Outcome::Right, 1);
        let two = answers(one, Ability::Reading, Outcome::Wrong, 3);
        assert_eq!(weakest(&abilities(&all(&two))), Ability::Debugging);
        let known = answers(two, Ability::Debugging, Outcome::Right, 3);
        let known = answers(known, Ability::Understanding, Outcome::Right, 2);
        assert_eq!(weakest(&abilities(&all(&known))), Ability::Reading);
    }

    #[test]
    fn calibration_says_nothing_before_5_answers() {
        let certain = |story: Story, outcome| story.then(answer(outcome, Confidence::Certain));
        let four = (0..4).fold(story(), |story, _| certain(story, Outcome::Right));
        let of = |story: &Story| calibration(&all(story))[2].right;
        assert_eq!((of(&four).answers, of(&four).percent), (4, None));
        let five = certain(four, Outcome::Wrong);
        assert_eq!((of(&five).answers, of(&five).percent), (5, Some(80)));
    }

    #[test]
    fn blanks_move_the_skill_dial() {
        let filled = |story: Story, outcome| {
            story.then(What::Answered(Answer {
                question: Question::Blank,
                ability: Ability::Understanding,
                outcome,
                confidence: None,
                seconds: 90,
            }))
        };
        let handed_back = |story: Story| {
            story.then(What::Skipped {
                question: Question::Blank,
                debt: Some("debt-1".to_string()),
                how: Some(HowSkipped::HandedBack),
                seconds: None,
            })
        };
        let dial = |level, story: &Story| skill_dial(level, &all(story));
        let start = story();
        assert_eq!(dial(1, &start), SkillDial::Small);
        let once = filled(start.clone(), Outcome::Right);
        assert_eq!(dial(2, &once), SkillDial::Medium);
        let thrice = filled(filled(once, Outcome::Right), Outcome::Close);
        assert_eq!(dial(2, &thrice), SkillDial::Large);
        assert_eq!(dial(2, &filled(thrice, Outcome::Wrong)), SkillDial::Medium);
        assert_eq!(dial(3, &handed_back(start.clone())), SkillDial::Small);
        for level in [0, 4, 5] {
            assert_eq!(dial(level, &start), SkillDial::None);
        }
    }
}
