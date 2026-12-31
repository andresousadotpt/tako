use super::*;
use crate::definitions::shipped::LOOP_FILES;

mod in_brackets;

const CAREFUL: &str = "\
# Our loop for the API
name: careful
model:
    name: sonnet # cheap
    effort: medium
stages:
    - stage: read
      arms: [reader, researcher] # both read

    # The plan comes from one arm
    - stage: plan
      arms: [splitter]
      prompt: |
          Put each migration in a step of its own.

          # Not a comment
    - gate: plan
    - stage: write
      arms: [writer]
      per: repo # one per repo
    # Two pairs of eyes
    - stage: review
      model:
          name: opus
          effort: high
      arms:
          - reviewer
          # Only for migrations
          - skeptic
      on_fail:
          back_to: write # never to plan
          max: 2
    - stage: keep
learning: full
";

fn path() -> &'static Path {
    Path::new("careful.yaml")
}

fn entry(at: usize) -> LoopEntry {
    parse(path(), CAREFUL).unwrap().fields.entries[at].clone()
}

fn stage(at: usize) -> LoopStage {
    match entry(at) {
        LoopEntry::Stage(stage) => stage,
        other => panic!("{other:?} isn't a stage"),
    }
}

fn after(change: LoopChange) -> String {
    changed(path(), CAREFUL, &change).unwrap()
}

fn set(at: usize, stage: LoopStage) -> LoopChange {
    let entry = LoopEntry::Stage(stage);
    LoopChange::Set { at, entry }
}

fn with(old: &str, new: &str) -> String {
    assert_eq!(CAREFUL.matches(old).count(), 1, "{old}");
    CAREFUL.replace(old, new)
}

#[test]
fn an_arm_goes_in_and_out_of_a_stage_and_the_comments_stay() {
    let mut read = stage(0);
    read.arms.push("migrator".to_string());
    assert_eq!(
        after(set(0, read)),
        with("researcher] # both", "researcher, migrator] # both")
    );

    let mut review = stage(4);
    review.arms = vec!["reviewer".to_string(), "tester".to_string()];
    assert_eq!(
        after(set(4, review)),
        with("          - skeptic\n", "          - tester\n")
    );
}

fn in_order(changes: &[LoopChange]) -> Result<String, CantChange> {
    changed_in_order(path(), CAREFUL, changes)
}

#[test]
fn an_arm_moves_to_another_stage_and_every_other_line_stays() {
    let mut read = stage(0);
    read.arms.push("skeptic".to_string());
    let mut review = stage(4);
    review.arms.retain(|arm| arm != "skeptic");
    let moved = with("researcher] # both", "researcher, skeptic] # both")
        .replace("          - skeptic\n", "");
    assert_eq!(in_order(&[set(0, read), set(4, review)]), Ok(moved));
}

#[test]
fn the_last_arm_of_a_stage_takes_the_stage_with_it() {
    let mut read = stage(0);
    read.arms.push("splitter".to_string());
    let after = in_order(&[set(0, read), LoopChange::Remove { at: 1 }]).unwrap();
    let fields = parse(path(), &after).unwrap().fields;
    let names: Vec<_> = fields.stages().map(|stage| stage.name.as_str()).collect();
    assert_eq!(names, ["read", "write", "review", "keep"]);
    assert!(after.contains("arms: [reader, researcher, splitter] # both read"));
}

#[test]
fn a_change_that_cant_be_made_stops_the_ones_before_it() {
    let mut read = stage(0);
    read.arms.push("writer".to_string());
    let refused = in_order(&[set(0, read), LoopChange::Remove { at: 3 }]);
    assert!(matches!(refused, Err(CantChange::HasAMistake(_))));
}

#[test]
fn a_new_field_goes_at_the_end_of_its_stage() {
    let mut read = stage(0);
    read.runs = StageRuns::PerStep;
    read.prompt = Some("Read the docs.\n\nThen the code.".to_string());
    assert_eq!(
        after(set(0, read)),
        with(
            "# both read\n",
            "# both read\n      per: step\n      prompt: |\n          Read the docs.\n\n          Then the code.\n"
        )
    );
}

#[test]
fn a_field_changes_or_goes_away_and_its_comment_stays_with_it() {
    let mut write = stage(3);
    write.runs = StageRuns::PerStep;
    assert_eq!(
        after(set(3, write.clone())),
        with("repo # one per repo", "step # one per repo")
    );
    write.runs = StageRuns::Once;
    assert_eq!(
        after(set(3, write)),
        with("      per: repo # one per repo\n", "")
    );

    let mut review = stage(4);
    review.on_fail.as_mut().unwrap().most_times = 3;
    review.model.as_mut().unwrap().effort = None;
    assert_eq!(
        after(set(4, review)),
        with("max: 2", "max: 3").replace("          effort: high\n", "")
    );
}

#[test]
fn a_stage_can_get_another_name() {
    let mut read = stage(0);
    read.name = "look".to_string();
    assert_eq!(after(set(0, read)), with("stage: read", "stage: look"));
}

#[test]
fn a_stage_moves_with_the_comment_above_it() {
    let moved = after(LoopChange::Move { from: 1, to: 0 });
    let plan = "    # The plan comes from one arm\n    - stage: plan\n      arms: [splitter]\n      prompt: |\n          Put each migration in a step of its own.\n\n          # Not a comment\n";
    let without = with(plan, "");
    assert_eq!(
        moved,
        without.replace("stages:\n", &format!("stages:\n{plan}"))
    );
    assert_eq!(
        changed(path(), &moved, &LoopChange::Move { from: 0, to: 1 }).unwrap(),
        CAREFUL
    );
    let last = after(LoopChange::Move { from: 0, to: 5 });
    assert!(last.contains("    - stage: keep\n    - stage: read\n      arms: [reader, researcher] # both read\nlearning: full\n"));
}

#[test]
fn a_stage_goes_away_with_the_comment_above_it() {
    let gone = after(LoopChange::Remove { at: 4 });
    assert!(gone.ends_with("# one per repo\n    - stage: keep\nlearning: full\n"));
}

#[test]
fn a_new_entry_goes_between_two_stages_or_at_the_end() {
    let gate = LoopEntry::CheckGate {
        text: Some("Read: the \"diff\" # all of it".to_string()),
    };
    let added = after(LoopChange::Add {
        at: 4,
        entry: gate.clone(),
    });
    let lines = "    - gate: check\n      text: \"Read: the \\\"diff\\\" # all of it\"\n";
    assert_eq!(
        added,
        with(
            "    # Two pairs of eyes\n",
            &format!("{lines}    # Two pairs of eyes\n")
        )
    );
    let last = after(LoopChange::Add { at: 6, entry: gate });
    assert!(last.ends_with(&format!("    - stage: keep\n{lines}learning: full\n")));
}

#[test]
fn the_loop_gets_a_model_changes_it_and_loses_it() {
    let model = |name: &str| {
        Some(ModelSetting {
            agent: None,
            name: Some(name.to_string()),
            effort: Some("medium".to_string()),
        })
    };
    let to = |model| LoopChange::Model { model };
    assert_eq!(
        after(to(model("opus"))),
        with("sonnet # cheap", "opus # cheap")
    );
    let without = after(to(None));
    assert_eq!(
        without,
        with("model:\n    name: sonnet # cheap\n    effort: medium\n", "")
    );
    assert_eq!(
        changed(path(), &without, &to(model("sonnet"))).unwrap(),
        with(" # cheap", "")
    );
}

#[test]
fn a_stage_on_one_line_is_written_again() {
    let text = "name: careful\nstages:\n    - { stage: read, arms: [reader] }\n    - stage: keep\n";
    let mut read = stage(0);
    read.arms = vec!["skeptic".to_string()];
    assert_eq!(
        changed(path(), text, &set(0, read)).unwrap(),
        "name: careful\nstages:\n    - stage: read\n      arms: [skeptic]\n    - stage: keep\n"
    );
}

#[test]
fn a_list_that_isnt_indented_stays_that_way() {
    let text =
        "name: careful\nstages:\n- stage: read\n  arms: [reader]\n- stage: keep\nlearning: none\n";
    let moved = changed(path(), text, &LoopChange::Move { from: 1, to: 0 }).unwrap();
    assert_eq!(
        moved,
        "name: careful\nstages:\n- stage: keep\n- stage: read\n  arms: [reader]\nlearning: none\n"
    );
}

#[test]
fn a_change_that_breaks_the_loop_says_why() {
    let CantChange::HasAMistake(error) =
        changed(path(), CAREFUL, &LoopChange::Remove { at: 3 }).unwrap_err()
    else {
        panic!("the change must break the loop");
    };
    assert_eq!(error.message, "No earlier stage with arms is named write.");
    let outside = changed(path(), CAREFUL, &LoopChange::Remove { at: 6 });
    assert_eq!(outside, Err(CantChange::NoSuchEntry));
}

#[test]
fn every_entry_of_a_shipped_loop_can_move_and_come_back() {
    for (file, text) in LOOP_FILES {
        let path = Path::new(file);
        let entries = parse(path, text).unwrap().fields.entries;
        assert_eq!(first_and_last_lines(text).len(), entries.len());
        for (at, entry) in entries.iter().enumerate().skip(1) {
            let entry = entry.clone();
            let same = changed(path, text, &LoopChange::Set { at, entry });
            assert_eq!(same.unwrap(), *text);
            if let Ok(moved) = changed(
                path,
                text,
                &LoopChange::Move {
                    from: at,
                    to: at - 1,
                },
            ) {
                let back = LoopChange::Move {
                    from: at - 1,
                    to: at,
                };
                assert_eq!(changed(path, &moved, &back).unwrap(), *text);
            }
        }
    }
}
