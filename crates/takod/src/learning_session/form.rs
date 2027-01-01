use tako_protocol::learner::SkillDial;
use tako_protocol::learning_session::{Form, YouSaid};
use tako_protocol::task::Confidence;

use super::pretest::{self, Asked, Pretest};
use crate::loops::record::TaskRun;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Moves {
    Up,
    Down,
    Stays,
}

pub fn of(run: &TaskRun) -> Option<Form> {
    let own = run.learns.as_ref()?;
    if pretest::still_decides(run) || run.explores() {
        return None;
    }
    let moves = match &own.pretest {
        Some(Pretest::Asked(asked)) => moved_by(asked),
        _ => Moves::Stays,
    };
    Some(moved(of_level(own.level), moves))
}

pub fn size(form: Form, dial: SkillDial) -> SkillDial {
    match form {
        Form::ExampleFirst => SkillDial::Small,
        Form::TryFirst => dial.max(SkillDial::Small),
        Form::WriteItAll => SkillDial::Large,
    }
}

fn of_level(level: u8) -> Form {
    match level {
        0 | 1 => Form::ExampleFirst,
        2 | 3 => Form::TryFirst,
        _ => Form::WriteItAll,
    }
}

fn moved_by(asked: &Asked) -> Moves {
    if asked.said.len() < asked.questions.len() {
        return Moves::Stays;
    }
    let was_right = |you: YouSaid| you == YouSaid::Right;
    let knew_it = |confidence| confidence != Some(Confidence::Guessing);
    let mut said = asked.said.iter();
    if said
        .clone()
        .all(|own| was_right(own.you) && knew_it(own.confidence))
    {
        Moves::Up
    } else if !said.any(|own| was_right(own.you)) {
        Moves::Down
    } else {
        Moves::Stays
    }
}

fn moved(form: Form, moves: Moves) -> Form {
    match (form, moves) {
        (Form::ExampleFirst, Moves::Up) | (Form::WriteItAll, Moves::Down) => Form::TryFirst,
        (Form::TryFirst, Moves::Up) => Form::WriteItAll,
        (Form::TryFirst, Moves::Down) => Form::ExampleFirst,
        (form, _) => form,
    }
}

#[cfg(test)]
mod tests {
    use tako_protocol::arm::ArmId;
    use tako_protocol::learner::Ability;
    use tako_protocol::learning_session::ShownAt;

    use super::super::pretest::{AskedQuestion, Said};
    use super::*;

    const RIGHT: (YouSaid, Option<Confidence>) = (YouSaid::Right, Some(Confidence::Certain));
    const LUCKY: (YouSaid, Option<Confidence>) = (YouSaid::Right, Some(Confidence::Guessing));
    const WRONG: (YouSaid, Option<Confidence>) = (YouSaid::Wrong, Some(Confidence::Certain));
    const GAP: (YouSaid, Option<Confidence>) = (YouSaid::DontKnow, None);

    fn after(said: &[(YouSaid, Option<Confidence>)]) -> Moves {
        let question = AskedQuestion {
            text: "What is saved?".to_string(),
            ability: Ability::Understanding,
            choices: Vec::new(),
            right: 0,
            answer: String::new(),
            at: ShownAt::Page { url: String::new() },
        };
        let said = said
            .iter()
            .map(|(you, confidence)| Said {
                you: *you,
                confidence: *confidence,
            })
            .collect();
        moved_by(&Asked {
            by: ArmId("coach-1".to_string()),
            questions: vec![question.clone(), question],
            look_for: String::new(),
            said,
            is_skipped: false,
        })
    }

    #[test]
    fn your_level_picks_the_form() {
        let forms: Vec<Form> = (0..=5).map(of_level).collect();
        assert_eq!(
            forms,
            [
                Form::ExampleFirst,
                Form::ExampleFirst,
                Form::TryFirst,
                Form::TryFirst,
                Form::WriteItAll,
                Form::WriteItAll,
            ]
        );
    }

    #[test]
    fn the_pretest_moves_the_form_only_when_you_knew_it_all_or_nothing() {
        assert_eq!(after(&[RIGHT, RIGHT]), Moves::Up);
        assert_eq!(after(&[RIGHT, LUCKY]), Moves::Stays);
        assert_eq!(after(&[RIGHT, WRONG]), Moves::Stays);
        assert_eq!(after(&[WRONG, GAP]), Moves::Down);
        assert_eq!(after(&[RIGHT]), Moves::Stays);
        assert_eq!(after(&[]), Moves::Stays);
    }

    #[test]
    fn the_form_moves_by_one_and_stays_inside() {
        assert_eq!(moved(Form::ExampleFirst, Moves::Up), Form::TryFirst);
        assert_eq!(moved(Form::ExampleFirst, Moves::Down), Form::ExampleFirst);
        assert_eq!(moved(Form::WriteItAll, Moves::Up), Form::WriteItAll);
        assert_eq!(moved(Form::WriteItAll, Moves::Down), Form::TryFirst);
    }

    #[test]
    fn your_skill_dial_sets_only_the_size_of_the_middle_form() {
        for (form, dial, size_of_it) in [
            (Form::ExampleFirst, SkillDial::Large, SkillDial::Small),
            (Form::TryFirst, SkillDial::None, SkillDial::Small),
            (Form::TryFirst, SkillDial::Medium, SkillDial::Medium),
            (Form::WriteItAll, SkillDial::Small, SkillDial::Large),
        ] {
            assert_eq!(size(form, dial), size_of_it);
        }
    }
}
