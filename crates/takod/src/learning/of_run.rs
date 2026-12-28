use serde::{Deserialize, Serialize};
use tako_protocol::learner::Ability;
use tako_protocol::loop_file::{LoopFields, LoopLearning};
use tako_protocol::task::{Found, Intent, StepId};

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
    pub question: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub your_idea: Option<StepId>,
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
            question: fields.stages().find_map(|stage| stage.question.clone()),
            your_idea: None,
            coach: None,
        }
    }

    pub fn asks_for_a_guess(&self, found: &Found) -> AsksYou {
        if self.question.is_none() && !self.changes_files() {
            AsksYou::Never
        } else if Dose::of(found, self.dial, self.of_loop).has_a_guess() {
            AsksYou::Now
        } else if Dose::on_the_grid(found).has_a_guess() {
            AsksYou::NotButOwed
        } else {
            AsksYou::Never
        }
    }

    pub fn looks_for_a_cause(&self) -> bool {
        self.intent_of_loop == Some(Intent::Debug)
    }

    pub fn shows_evidence(&self) -> bool {
        self.looks_for_a_cause() && self.question.is_some()
    }

    pub fn ability(&self) -> Ability {
        match self.intent_of_loop {
            Some(Intent::Debug) => Ability::Debugging,
            Some(Intent::Explore) => Ability::Reading,
            _ => Ability::Understanding,
        }
    }

    fn changes_files(&self) -> bool {
        !matches!(
            self.intent_of_loop,
            Some(Intent::Debug | Intent::Explore | Intent::Research | Intent::Learning)
        )
    }
}
