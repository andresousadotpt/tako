use tako_protocol::loop_change::{LoopChange, LoopEdit};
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

pub fn is_the_last_arm(fields: &LoopFields, at: usize, arm: &str) -> bool {
    stage_at(fields, at).is_some_and(|stage| stage.arms == [arm])
}

pub fn move_arm(
    fields: &LoopFields,
    arm: &str,
    from: usize,
    to: usize,
) -> Option<(Vec<LoopChange>, usize)> {
    let add = add_arm(fields, to, arm)?;
    let remove = remove_arm(fields, from, arm)?;
    let is_one_place_back = from < to && is_the_last_arm(fields, from, arm);
    let to = to - usize::from(is_one_place_back);
    Some((vec![add, remove], to))
}

pub fn move_to_a_new_stage(
    fields: &LoopFields,
    arm: &str,
    from: usize,
    name: &str,
) -> Option<(Vec<LoopChange>, usize)> {
    let add = new_stage(fields, name, arm);
    let remove = remove_arm(fields, from, arm)?;
    let to = after_the_last_one(fields) - usize::from(is_the_last_arm(fields, from, arm));
    Some((vec![add, remove], to))
}

pub fn sends_work_back_to(fields: &LoopFields, at: usize) -> Option<&LoopStage> {
    let name = &stage_at(fields, at)?.name;
    let sends_there = |stage: &&LoopStage| {
        let back = stage.on_fail.as_ref();
        back.is_some_and(|back| back.stage == *name)
    };
    fields.stages().find(sends_there)
}

pub fn stages_it_can_be_in<'a>(
    fields: &'a LoopFields,
    arm: &str,
    from: usize,
) -> Vec<(usize, &'a LoopStage)> {
    let entries = (0..fields.entries.len()).filter_map(|at| Some((at, stage_at(fields, at)?)));
    entries
        .filter(|(at, stage)| {
            let has_it = stage.arms.iter().any(|own| own == arm);
            *at == from || (!stage.arms.is_empty() && !has_it)
        })
        .collect()
}

pub fn changes_in(edit: &LoopEdit) -> &[LoopChange] {
    match edit {
        LoopEdit::Change { change } => std::slice::from_ref(change),
        LoopEdit::Changes { changes } => changes,
        LoopEdit::Text { .. } => &[],
    }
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

pub fn can_be_done_again(edit: &LoopEdit, before: &LoopFields, now: &LoopFields) -> bool {
    match edit {
        LoopEdit::Text { .. }
        | LoopEdit::Change {
            change: LoopChange::Model { .. },
        } => true,
        LoopEdit::Change {
            change: LoopChange::Set { at, .. } | LoopChange::Remove { at },
        } => before.entries.get(*at) == now.entries.get(*at),
        LoopEdit::Change {
            change: LoopChange::Add { .. } | LoopChange::Move { .. },
        }
        | LoopEdit::Changes { .. } => before.entries == now.entries,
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
        let remove = |at: usize| LoopChange::Remove { at };
        let one = |at: usize| LoopEdit::Change { change: remove(at) };
        assert!(can_be_done_again(&one(2), &before, &before));
        assert!(!can_be_done_again(&one(2), &before, &now));
        assert!(can_be_done_again(&one(0), &before, &now));
        let changes = vec![remove(0)];
        let in_order = LoopEdit::Changes { changes };
        assert!(can_be_done_again(&in_order, &before, &before));
        assert!(!can_be_done_again(&in_order, &before, &now));
    }

    fn after((changes, at): (Vec<LoopChange>, usize)) -> (Vec<(String, Vec<String>)>, String) {
        let start = feature();
        let changes = changes.iter();
        let after = changes.fold(start, |fields, change| change.applied_to(&fields).unwrap());
        let shown = after.stages().filter(|stage| !stage.arms.is_empty());
        let shown = shown.map(|stage| (stage.name.clone(), stage.arms.clone()));
        let moved_to = stage_at(&after, at).unwrap().name.clone();
        (shown.collect(), moved_to)
    }

    fn is(name: &str, arms: &[&str]) -> (String, Vec<String>) {
        let arms = arms.iter().map(|arm| arm.to_string());
        (name.to_string(), arms.collect())
    }

    #[test]
    fn an_arm_moves_to_a_stage_that_doesnt_have_it() {
        let moved = move_arm(&feature(), "reader", 0, 2).unwrap();
        let stages = vec![
            is("read", &["researcher"]),
            is("write", &["writer", "reader"]),
        ];
        assert_eq!(after(moved), (stages, "write".to_string()));
        assert_eq!(move_arm(&feature(), "reader", 0, 0), None);
        assert_eq!(move_arm(&feature(), "tester", 0, 2), None);
    }

    #[test]
    fn the_last_arm_takes_its_stage_with_it() {
        let moved = move_arm(&feature(), "writer", 2, 0).unwrap();
        let stages = vec![is("read", &["reader", "researcher", "writer"])];
        assert_eq!(after(moved), (stages, "read".to_string()));
        let moved = move_to_a_new_stage(&feature(), "writer", 2, "build").unwrap();
        let stages = vec![
            is("read", &["reader", "researcher"]),
            is("build", &["writer"]),
        ];
        assert_eq!(after(moved), (stages, "build".to_string()));
    }

    #[test]
    fn the_menu_leaves_out_stages_that_have_the_arm_or_no_arm() {
        let names = |fields: &LoopFields, arm: &str, from: usize| -> Vec<String> {
            let stages = stages_it_can_be_in(fields, arm, from).into_iter();
            stages.map(|(_, stage)| stage.name.clone()).collect()
        };
        assert_eq!(names(&feature(), "reader", 0), ["read", "write"]);
        let twice = loop_of(json!([
            stage("read", &["reader"]),
            stage("write", &["writer", "reader"]),
            stage("test", &["tester"]),
        ]));
        assert_eq!(names(&twice, "reader", 0), ["read", "test"]);
    }

    #[test]
    fn a_stage_that_gets_work_back_is_found() {
        let mut review = stage("review", &["reviewer"]);
        review["on_fail"] = json!({"stage": "write", "most_times": 2});
        let fields = loop_of(json!([stage("write", &["writer"]), review]));
        let sender = sends_work_back_to(&fields, 0).unwrap();
        assert_eq!(sender.name, "review");
        assert_eq!(sends_work_back_to(&fields, 1), None);
    }
}
