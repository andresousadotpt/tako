use tako_protocol::loop_change::LoopChange;
use tako_protocol::loop_file::{LoopEntry, LoopFields, LoopStage, StageRuns};

use super::layout::{is_on_the_canvas, neighbor};

pub fn stage_at(fields: &LoopFields, at: usize) -> Option<&LoopStage> {
    match fields.entries.get(at)? {
        LoopEntry::Stage(stage) => Some(stage),
        LoopEntry::PlanGate | LoopEntry::CheckGate { .. } => None,
    }
}

pub fn in_stage(
    fields: &LoopFields,
    at: usize,
    change: impl FnOnce(&mut LoopStage),
) -> Option<LoopChange> {
    let before = stage_at(fields, at)?;
    let mut after = before.clone();
    change(&mut after);
    let is_changed = after != *before;
    let entry = LoopEntry::Stage(after);
    is_changed.then_some(LoopChange::Set { at, entry })
}

pub fn add_arm(fields: &LoopFields, at: usize, arm: &str) -> Option<LoopChange> {
    in_stage(fields, at, |stage| {
        if !stage.arms.iter().any(|own| own == arm) {
            stage.arms.push(arm.to_string());
        }
    })
}

pub fn remove_arm(fields: &LoopFields, at: usize, arm: &str) -> Option<LoopChange> {
    let is_the_last_arm = stage_at(fields, at)?.arms == [arm];
    if is_the_last_arm {
        return Some(LoopChange::Remove { at });
    }
    in_stage(fields, at, |stage| stage.arms.retain(|own| own != arm))
}

pub fn move_one_place(fields: &LoopFields, at: usize, is_before: bool) -> Option<LoopChange> {
    let to = neighbor(fields, at, is_before)?;
    Some(LoopChange::Move { from: at, to })
}

pub fn new_stage(fields: &LoopFields, name: &str, arm: &str) -> LoopChange {
    LoopChange::Add {
        at: after_the_last_one(fields),
        entry: LoopEntry::Stage(LoopStage {
            name: name.to_string(),
            arms: vec![arm.to_string()],
            prompt: None,
            question: None,
            runs: StageRuns::Once,
            model: None,
            on_fail: None,
        }),
    }
}

pub fn new_gate(fields: &LoopFields) -> LoopChange {
    LoopChange::Add {
        at: after_the_last_one(fields),
        entry: LoopEntry::CheckGate { text: None },
    }
}

fn after_the_last_one(fields: &LoopFields) -> usize {
    let last = fields.entries.iter().rposition(is_on_the_canvas);
    last.map_or(fields.entries.len(), |last| last + 1)
}

pub fn stages_before(fields: &LoopFields, at: usize) -> Vec<&LoopStage> {
    let before = fields.entries.iter().take(at);
    before
        .filter_map(|entry| match entry {
            LoopEntry::Stage(stage) if !stage.arms.is_empty() => Some(stage),
            _ => None,
        })
        .collect()
}

pub fn can_be_done_again(change: &LoopChange, before: &LoopFields, now: &LoopFields) -> bool {
    match change {
        LoopChange::Model { .. } => true,
        LoopChange::Set { at, .. } | LoopChange::Remove { at } => {
            before.entries.get(*at) == now.entries.get(*at)
        }
        LoopChange::Add { .. } | LoopChange::Move { .. } => before.entries == now.entries,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn loop_of(entries: Value) -> LoopFields {
        serde_json::from_value(json!({
            "shown_name": null, "intent": null, "learning": "auto", "model": null,
            "entries": entries,
        }))
        .unwrap()
    }

    fn stage(name: &str, arms: &[&str]) -> Value {
        json!({
            "kind": "stage", "name": name, "arms": arms, "runs": "once",
            "model": null, "on_fail": null,
        })
    }

    fn feature() -> LoopFields {
        loop_of(json!([
            stage("read", &["reader", "researcher"]),
            stage("predict", &[]),
            stage("write", &["writer"]),
            stage("keep", &[]),
        ]))
    }

    #[test]
    fn an_arm_is_in_a_stage_only_once() {
        assert_eq!(add_arm(&feature(), 0, "reader"), None);
        let Some(LoopChange::Set { at: 0, entry }) = add_arm(&feature(), 0, "tester") else {
            panic!("the arm goes in");
        };
        let LoopEntry::Stage(stage) = entry else {
            panic!("it stays a stage");
        };
        assert_eq!(stage.arms, ["reader", "researcher", "tester"]);
    }

    #[test]
    fn a_stage_goes_away_with_its_last_arm() {
        assert_eq!(
            remove_arm(&feature(), 2, "writer"),
            Some(LoopChange::Remove { at: 2 })
        );
        assert!(matches!(
            remove_arm(&feature(), 0, "reader"),
            Some(LoopChange::Set { at: 0, .. })
        ));
    }

    #[test]
    fn a_new_entry_goes_before_the_stages_the_canvas_hides() {
        let LoopChange::Add { at, .. } = new_gate(&feature()) else {
            panic!("a gate is added");
        };
        assert_eq!(at, 3);
        assert_eq!(
            move_one_place(&feature(), 2, true),
            Some(LoopChange::Move { from: 2, to: 0 })
        );
        assert_eq!(move_one_place(&feature(), 2, false), None);
    }

    #[test]
    fn a_change_is_done_again_only_where_the_file_is_still_the_same() {
        let before = feature();
        let mut now = feature();
        now.entries.remove(1);
        let write = LoopChange::Remove { at: 2 };
        assert!(can_be_done_again(&write, &before, &before));
        assert!(!can_be_done_again(&write, &before, &now));
        assert!(can_be_done_again(
            &LoopChange::Remove { at: 0 },
            &before,
            &now
        ));
    }
}
