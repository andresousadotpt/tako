use std::collections::BTreeSet;

use tako_protocol::arm::ArmId;

use super::question::Progress;

#[derive(Debug, Default)]
pub struct Round {
    asked: Vec<ArmId>,
    waited: BTreeSet<ArmId>,
}

impl Round {
    pub fn follow(&mut self, waiting: &[ArmId], shown: Option<&ArmId>) -> Option<ArmId> {
        let has_new = waiting.iter().any(|arm| !self.waited.contains(arm));
        let answered = shown.is_some_and(|arm| self.waited.contains(arm) && !waiting.contains(arm));
        let shows_a_question = shown.is_some_and(|arm| waiting.contains(arm));
        self.waited = waiting.iter().cloned().collect();
        self.add(waiting);
        let moves = (has_new || answered) && !shows_a_question;
        waiting.first().filter(|_| moves).cloned()
    }

    pub fn progress(&self) -> Option<Progress> {
        (self.asked.len() > 1).then(|| Progress {
            number: self.asked.len() - self.waited.len() + 1,
            total: self.asked.len(),
        })
    }

    fn add(&mut self, waiting: &[ArmId]) {
        if waiting.is_empty() {
            self.asked.clear();
        }
        for arm in waiting {
            if !self.asked.contains(arm) {
                self.asked.push(arm.clone());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arms(names: &[&str]) -> Vec<ArmId> {
        names.iter().map(|name| ArmId(name.to_string())).collect()
    }

    fn arm(name: &str) -> ArmId {
        ArmId(name.to_string())
    }

    #[test]
    fn a_new_question_shows_its_arm() {
        let mut round = Round::default();
        let next = round.follow(&arms(&["writer"]), Some(&arm("reader")));
        assert_eq!(next, Some(arm("writer")));
    }

    #[test]
    fn a_new_question_leaves_the_one_you_read() {
        let mut round = Round::default();
        round.follow(&arms(&["writer"]), Some(&arm("writer")));
        let next = round.follow(&arms(&["tester", "writer"]), Some(&arm("writer")));
        assert_eq!(next, None);
    }

    #[test]
    fn an_answer_shows_the_next_arm_that_waits() {
        let mut round = Round::default();
        round.follow(&arms(&["writer", "tester"]), Some(&arm("writer")));
        let next = round.follow(&arms(&["tester"]), Some(&arm("writer")));
        assert_eq!(next, Some(arm("tester")));
    }

    #[test]
    fn you_can_look_at_an_arm_that_doesnt_wait() {
        let mut round = Round::default();
        round.follow(&arms(&["writer"]), Some(&arm("writer")));
        assert_eq!(round.follow(&arms(&["writer"]), Some(&arm("reader"))), None);
    }

    #[test]
    fn counts_your_answers_until_no_arm_waits() {
        let mut round = Round::default();
        round.follow(&arms(&["writer", "tester", "reviewer"]), None);
        let place = |round: &Round| {
            round
                .progress()
                .map(|progress| (progress.number, progress.total))
        };
        assert_eq!(place(&round), Some((1, 3)));
        round.follow(&arms(&["tester", "reviewer"]), None);
        assert_eq!(place(&round), Some((2, 3)));
        round.follow(&[], None);
        round.follow(&arms(&["writer"]), None);
        assert_eq!(place(&round), None);
    }
}
