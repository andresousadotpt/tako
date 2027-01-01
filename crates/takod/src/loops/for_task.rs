use serde::{Deserialize, Serialize};
use tako_protocol::loop_file::LoopStage;
use tako_protocol::model::ModelSetting;
use tako_protocol::task::{Found, FoundPart, Intent, Stakes};

use super::read_prompt::Reading;

const READER: &str = "reader";
const RESEARCHER: &str = "researcher";
const SPLITTER: &str = "splitter";
const TESTER: &str = "tester";
const REVIEWER: &str = "reviewer";
const SKEPTIC: &str = "skeptic";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PickedBy {
    #[default]
    You,
    Auto,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Spot {
    pub stage: String,
    pub arm: String,
}

impl Spot {
    pub fn of(stage: &LoopStage, arm: &str) -> Spot {
        Spot {
            stage: stage.name.clone(),
            arm: arm.to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForThisTask {
    pub picked_by: PickedBy,
    pub found: Found,
    pub names_only_docs: bool,
    pub repos: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub you_changed: Vec<FoundPart>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub added: Vec<Spot>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub left_out: Vec<Spot>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub models: Vec<(Spot, ModelSetting)>,
}

impl ForThisTask {
    pub fn new(reading: Reading, picked_by: PickedBy, repos: usize) -> ForThisTask {
        ForThisTask {
            picked_by,
            found: reading.found,
            names_only_docs: reading.names_only_docs,
            repos,
            you_changed: Vec::new(),
            added: Vec::new(),
            left_out: Vec::new(),
            models: Vec::new(),
        }
    }

    pub fn in_another_loop(self, picked_by: PickedBy) -> ForThisTask {
        ForThisTask {
            picked_by,
            added: Vec::new(),
            left_out: Vec::new(),
            models: Vec::new(),
            ..self
        }
    }

    pub fn needs(&self, stage: &LoopStage, arm: &str) -> bool {
        let spot = Spot::of(stage, arm);
        if self.added.contains(&spot) {
            return true;
        }
        !self.left_out.contains(&spot) && self.has_a_reason(stage, arm)
    }

    fn has_a_reason(&self, stage: &LoopStage, arm: &str) -> bool {
        let has_its_own_job = stage.prompt.is_some();
        if self.picked_by == PickedBy::You || has_its_own_job {
            return true;
        }
        let has_more_repos = self.repos > 1;
        let is_high = self.found.stakes == Stakes::High;
        let asks_for_a_prediction = is_high || !self.found.known;
        match arm {
            READER => !self.found.known || has_more_repos,
            RESEARCHER => matches!(self.found.intent, Intent::Research | Intent::Learning),
            SPLITTER => has_more_repos || (asks_for_a_prediction && !self.names_only_docs),
            TESTER | REVIEWER => is_high || !self.names_only_docs,
            SKEPTIC => is_high,
            _ => true,
        }
    }

    pub fn add(&mut self, spot: Spot) {
        self.left_out.retain(|other| *other != spot);
        if !self.added.contains(&spot) {
            self.added.push(spot);
        }
    }

    pub fn leave_out(&mut self, spot: Spot) {
        self.added.retain(|other| *other != spot);
        if !self.left_out.contains(&spot) {
            self.left_out.push(spot);
        }
    }

    pub fn set_model(&mut self, spot: Spot, model: Option<ModelSetting>) {
        self.models.retain(|(other, _)| *other != spot);
        self.models.extend(model.map(|model| (spot, model)));
    }

    pub fn model_of(&self, stage: &LoopStage, arm: &str) -> Option<ModelSetting> {
        let spot = Spot::of(stage, arm);
        let own = self.models.iter().find(|(other, _)| *other == spot);
        own.map(|(_, model)| model.clone())
    }

    pub fn you_know_it(&mut self, known: bool) {
        self.found.known = known;
        self.you_change(FoundPart::Area);
    }

    pub fn you_set_the_stakes(&mut self, stakes: Stakes) {
        self.found.stakes = stakes;
        self.you_change(FoundPart::Stakes);
    }

    pub fn you_set_the_intent(&mut self, intent: Intent) {
        self.found.intent = intent;
        self.you_change(FoundPart::Intent);
    }

    fn you_change(&mut self, part: FoundPart) {
        if !self.you_changed.contains(&part) {
            self.you_changed.push(part);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::definitions::shipped_loops;

    fn found(intent: Intent) -> Found {
        Found {
            intent,
            area: None,
            known: true,
            stakes: Stakes::Low,
        }
    }

    fn task(found: Found, names_only_docs: bool, repos: usize) -> ForThisTask {
        let reading = Reading {
            found,
            names_only_docs,
        };
        ForThisTask::new(reading, PickedBy::Auto, repos)
    }

    fn who_plays(loop_name: &str, task: &ForThisTask) -> Vec<String> {
        let loops = shipped_loops();
        let picked = loops.iter().find(|own| own.name == loop_name).unwrap();
        let arms = picked.fields.stages().flat_map(|stage| {
            let needed = stage.arms.iter().filter(|arm| task.needs(stage, arm));
            needed.cloned().collect::<Vec<_>>()
        });
        arms.collect()
    }

    #[test]
    fn auto_starts_only_the_arms_with_a_reason() {
        let known = found(Intent::Feature);
        let new = Found {
            known: false,
            ..known.clone()
        };
        let high = Found {
            stakes: Stakes::High,
            ..new.clone()
        };
        let code = ["writer", "tester", "reviewer"];
        let new_code = ["reader", "splitter", "writer", "tester", "reviewer"];
        for (task, wanted) in [
            (task(known.clone(), true, 1), &["writer"][..]),
            (task(new.clone(), true, 1), &["reader", "writer"][..]),
            (task(known.clone(), false, 1), &code[..]),
            (task(new, false, 1), &new_code[..]),
            (task(known, false, 2), &new_code[..]),
            (
                task(high, false, 1),
                &[&new_code[..], &["skeptic"]].concat(),
            ),
        ] {
            assert_eq!(who_plays("feature", &task), wanted, "{task:?}");
        }
    }

    #[test]
    fn an_arm_with_its_own_job_in_a_stage_always_plays() {
        let task = task(found(Intent::Debug), true, 1);
        assert_eq!(who_plays("debug", &task), ["splitter", "tester", "writer"]);
        assert_eq!(who_plays("explore", &task), ["reader", "splitter"]);
        assert_eq!(who_plays("research", &task), ["researcher", "reviewer"]);
        assert_eq!(who_plays("learning", &task), ["researcher", "writer"]);
    }

    #[test]
    fn every_arm_plays_in_a_loop_you_picked() {
        let task = ForThisTask {
            picked_by: PickedBy::You,
            ..task(found(Intent::Feature), true, 1)
        };
        assert_eq!(who_plays("feature", &task).len(), 7);
    }

    #[test]
    fn your_change_wins_over_the_rules() {
        let mut task = task(found(Intent::Feature), true, 1);
        let spot = |stage: &str, arm: &str| Spot {
            stage: stage.to_string(),
            arm: arm.to_string(),
        };
        task.add(spot("test", "tester"));
        assert_eq!(who_plays("feature", &task), ["writer", "tester"]);
        task.found.stakes = Stakes::High;
        task.leave_out(spot("test", "tester"));
        let left = who_plays("feature", &task);
        assert!(!left.contains(&"tester".to_string()), "{left:?}");
        assert!(left.contains(&"skeptic".to_string()), "{left:?}");
    }
}
