use serde::{Deserialize, Serialize};
use tako_protocol::loop_file::{LoopFields, LoopLearning};
use tako_protocol::task::{Found, Intent};

use super::coach::Coach;
use super::dial::LearningDial;
use super::dose::Dose;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LearningOfRun {
    pub dial: LearningDial,
    pub of_loop: LoopLearning,
    pub intent_of_loop: Option<Intent>,
    pub has_compared: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coach: Option<Coach>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AsksYou {
    Now,
    NotButOwed,
    Never,
}

impl LearningOfRun {
    pub fn new(dial: LearningDial, fields: &LoopFields) -> LearningOfRun {
        LearningOfRun {
            dial,
            of_loop: fields.learning,
            intent_of_loop: fields.intent,
            has_compared: false,
            coach: None,
        }
    }

    pub fn asks_for_a_guess(&self, found: &Found) -> AsksYou {
        if !self.changes_files() {
            AsksYou::Never
        } else if Dose::of(found, self.dial, self.of_loop).has_a_guess() {
            AsksYou::Now
        } else if Dose::on_the_grid(found).has_a_guess() {
            AsksYou::NotButOwed
        } else {
            AsksYou::Never
        }
    }

    fn changes_files(&self) -> bool {
        !matches!(
            self.intent_of_loop,
            Some(Intent::Debug | Intent::Explore | Intent::Research | Intent::Learning)
        )
    }
}
