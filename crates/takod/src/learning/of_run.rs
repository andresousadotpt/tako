use serde::{Deserialize, Serialize};
use tako_protocol::learner::{Ability, Question};
use tako_protocol::loop_file::{LoopFields, LoopLearning};
use tako_protocol::repo_settings::LearningDial;
use tako_protocol::task::{Found, Intent, Stakes, StepId};
use time::OffsetDateTime;

use super::coach::Coach;
use super::dose::Dose;
use super::keep::{MayBecomeAnItem, Scribe};
use super::reasons::Reasons;
use crate::practice::FixedError;
use crate::timestamp;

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
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub has_an_explain_back: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_left_out: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub your_part_is_left_out: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub why_is_a_pick: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasons: Option<Reasons>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub took_seconds: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stub: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub a_part_is_yours: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub has_kept: bool,
    #[serde(default)]
    pub flash_round_seconds: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scribe: Option<Scribe>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fixed: Option<FixedError>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub scribe_failed: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub may_become: Vec<MayBecomeAnItem>,
    #[serde(default)]
    pub items_made: usize,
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
            has_an_explain_back: false,
            is_left_out: false,
            your_part_is_left_out: false,
            why_is_a_pick: false,
            reasons: None,
            started_at: Some(timestamp::now()),
            took_seconds: None,
            stub: None,
            a_part_is_yours: false,
            has_kept: false,
            flash_round_seconds: 0,
            scribe: None,
            fixed: None,
            scribe_failed: false,
            may_become: Vec::new(),
            items_made: 0,
        }
    }

    pub fn asks_for_a_guess(&self, found: &Found) -> AsksYou {
        if self.question.is_none() && !self.changes_files() {
            AsksYou::Never
        } else if self.dose(found).has_a_guess() {
            AsksYou::Now
        } else if Dose::on_the_grid(found).has_a_guess() {
            AsksYou::NotButOwed
        } else {
            AsksYou::Never
        }
    }

    pub fn asks_why_its_safe(&self, found: &Found) -> bool {
        found.stakes == Stakes::High && self.dose(found).teaches()
    }

    pub fn dose(&self, found: &Found) -> Dose {
        Dose::of(found, self.dial, self.of_loop)
    }

    pub fn just_ships(&self) -> bool {
        Dose::of_every_task(self.dial, self.of_loop) == Some(Dose::JustShip)
    }

    pub fn leaves_a_part(&self) -> bool {
        let you_learn = match self.of_loop {
            LoopLearning::Full => true,
            LoopLearning::Auto => self.dial == LearningDial::Learn,
            LoopLearning::None => false,
        };
        you_learn && self.changes_files()
    }

    pub fn seconds_since_the_start(&self) -> Option<u32> {
        let start = timestamp::parse(self.started_at.as_deref()?)?;
        let took = OffsetDateTime::now_utc() - start;
        u32::try_from(took.whole_seconds()).ok()
    }

    pub fn looks_for_a_cause(&self) -> bool {
        self.intent_of_loop == Some(Intent::Debug)
    }

    pub fn shows_evidence(&self) -> bool {
        self.looks_for_a_cause() && self.question.is_some()
    }

    pub fn guess_type(&self) -> Question {
        if self.question.is_some() {
            Question::Hypothesis
        } else {
            Question::Guess
        }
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
