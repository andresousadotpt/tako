use tako_protocol::loop_file::LoopLearning;
use tako_protocol::repo_settings::LearningDial;
use tako_protocol::task::{Found, Stakes};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dose {
    JustShip,
    ExplainOnly,
    Light,
    Full,
}

impl Dose {
    pub fn on_the_grid(found: &Found) -> Dose {
        match (found.known, found.stakes) {
            (true, Stakes::Low) => Dose::JustShip,
            (true, Stakes::High) => Dose::ExplainOnly,
            (false, Stakes::Low) => Dose::Light,
            (false, Stakes::High) => Dose::Full,
        }
    }

    pub fn of(found: &Found, dial: LearningDial, of_loop: LoopLearning) -> Dose {
        Dose::of_every_task(dial, of_loop).unwrap_or_else(|| Dose::on_the_grid(found))
    }

    pub fn of_every_task(dial: LearningDial, of_loop: LoopLearning) -> Option<Dose> {
        match (of_loop, dial) {
            (LoopLearning::Full, _) | (LoopLearning::Auto, LearningDial::Learn) => Some(Dose::Full),
            (LoopLearning::None, _) | (LoopLearning::Auto, LearningDial::Ship) => {
                Some(Dose::JustShip)
            }
            (LoopLearning::Auto, LearningDial::Balanced) => None,
        }
    }

    pub fn teaches(self) -> bool {
        self != Dose::JustShip
    }

    pub fn most_items(self) -> usize {
        match self {
            Dose::JustShip => 0,
            Dose::ExplainOnly | Dose::Light => 1,
            Dose::Full => 3,
        }
    }

    pub fn has_a_guess(self) -> bool {
        matches!(self, Dose::Light | Dose::Full)
    }
}

#[cfg(test)]
mod tests {
    use tako_protocol::task::Intent;

    use super::*;

    fn found(known: bool, stakes: Stakes) -> Found {
        Found {
            intent: Intent::Feature,
            area: None,
            known,
            stakes,
        }
    }

    fn balanced(known: bool, stakes: Stakes) -> Dose {
        let found = found(known, stakes);
        Dose::of(&found, LearningDial::Balanced, LoopLearning::Auto)
    }

    #[test]
    fn balanced_follows_the_grid() {
        assert_eq!(balanced(true, Stakes::Low), Dose::JustShip);
        assert_eq!(balanced(true, Stakes::High), Dose::ExplainOnly);
        assert_eq!(balanced(false, Stakes::Low), Dose::Light);
        assert_eq!(balanced(false, Stakes::High), Dose::Full);
    }

    #[test]
    fn the_loop_wins_over_the_dial_and_the_dial_over_the_grid() {
        let known = found(true, Stakes::Low);
        let new = found(false, Stakes::High);
        let of = |found, dial, of_loop| Dose::of(found, dial, of_loop);
        use LearningDial::{Learn, Ship};
        assert_eq!(of(&known, Learn, LoopLearning::Auto), Dose::Full);
        assert_eq!(of(&new, Ship, LoopLearning::Auto), Dose::JustShip);
        assert_eq!(of(&new, Learn, LoopLearning::None), Dose::JustShip);
        assert_eq!(of(&known, Ship, LoopLearning::Full), Dose::Full);
    }
}
