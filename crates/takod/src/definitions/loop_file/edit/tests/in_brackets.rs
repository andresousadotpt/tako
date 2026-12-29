use serde_json::Value;
use tako_protocol::loop_file::LoopFields;

use super::*;
use crate::yaml;

const ONE_LINE: &str = "name: careful\nstages: [{stage: write, arms: [writer]}, {stage: review, arms: [reviewer, skeptic], on_fail: {back_to: write, max: 2}}, {stage: keep}]\nlearning: full\n";

const WRITE: &str = "    - stage: write\n      arms: [writer]\n";
const REVIEW: &str = "    - stage: review\n      arms: [reviewer, skeptic]\n      on_fail:\n          back_to: write\n          max: 2\n";
const KEEP: &str = "    - stage: keep\n";

fn fields(text: &str) -> LoopFields {
    parse(path(), text).unwrap().fields
}

fn stage_of(text: &str, at: usize) -> LoopStage {
    match fields(text).entries.swap_remove(at) {
        LoopEntry::Stage(stage) => stage,
        other => panic!("{other:?} isn't a stage"),
    }
}

fn made(text: &str, change: LoopChange) -> String {
    let after = changed(path(), text, &change).unwrap();
    assert_eq!(fields(&after), change.applied_to(&fields(text)).unwrap());
    after
}

fn mistake(text: &str, change: LoopChange) -> String {
    match changed(path(), text, &change) {
        Err(CantChange::HasAMistake(error)) => error.message,
        other => panic!("the change must break the loop: {other:?}"),
    }
}

fn with_one_more_arm(text: &str, at: usize, arm: &str) -> LoopChange {
    let mut stage = stage_of(text, at);
    stage.arms.push(arm.to_string());
    set(at, stage)
}

fn gate(text: &str) -> LoopEntry {
    LoopEntry::CheckGate {
        text: Some(text.to_string()),
    }
}

fn head_and_tail(list: &str) -> String {
    format!("name: careful\nstages:\n{list}learning: full\n")
}

#[test]
fn a_list_on_one_line_gets_one_line_per_field() {
    let after = made(ONE_LINE, with_one_more_arm(ONE_LINE, 0, "migrator"));
    let write = "    - stage: write\n      arms: [writer, migrator]\n";
    assert_eq!(after, head_and_tail(&format!("{write}{REVIEW}{KEEP}")));
}

#[test]
fn a_stage_of_a_list_on_one_line_moves_and_goes_away() {
    let moved = made(ONE_LINE, LoopChange::Move { from: 2, to: 0 });
    assert_eq!(moved, head_and_tail(&format!("{KEEP}{WRITE}{REVIEW}")));
    let gone = made(ONE_LINE, LoopChange::Remove { at: 1 });
    assert_eq!(gone, head_and_tail(&format!("{WRITE}{KEEP}")));
}

#[test]
fn a_list_on_one_line_gets_a_new_entry() {
    let add = LoopChange::Add {
        at: 3,
        entry: gate("Ship it?"),
    };
    let added = made(ONE_LINE, add);
    let lines = "    - gate: check\n      text: Ship it?\n";
    assert_eq!(
        added,
        head_and_tail(&format!("{WRITE}{REVIEW}{KEEP}{lines}"))
    );
}

#[test]
fn a_stage_of_a_list_on_one_line_gets_every_field() {
    let mut write = stage_of(ONE_LINE, 0);
    write.runs = StageRuns::PerStep;
    write.prompt = Some("Write it.\nThen read it.".to_string());
    write.model = Some(ModelSetting {
        agent: None,
        name: Some("opus".to_string()),
        effort: None,
    });
    let after = made(ONE_LINE, set(0, write));
    let lines = "      per: step\n      model:\n          name: opus\n      prompt: |\n          Write it.\n          Then read it.\n";
    assert_eq!(
        after,
        head_and_tail(&format!("{WRITE}{lines}{REVIEW}{KEEP}"))
    );
}

#[test]
fn the_loops_model_leaves_a_list_in_brackets_as_it_is() {
    let model = Some(ModelSetting {
        agent: None,
        name: Some("opus".to_string()),
        effort: None,
    });
    assert_eq!(
        made(ONE_LINE, LoopChange::Model { model }),
        ONE_LINE.replace("stages:", "model:\n    name: opus\nstages:")
    );
}

#[test]
fn a_change_of_nothing_leaves_a_list_in_brackets_as_it_is() {
    let same = set(0, stage_of(ONE_LINE, 0));
    assert_eq!(made(ONE_LINE, same), ONE_LINE);
    let stays = LoopChange::Move { from: 1, to: 1 };
    assert_eq!(made(ONE_LINE, stays), ONE_LINE);
}

const SPREAD: &str = "\
# Our loop
name: careful
stages: [ # in order
    # Read first
    {stage: read, arms: [reader, researcher]}, # both read

    # One writer
    {stage: write, # builds it
     arms: [
       writer # only one
     ], per: repo}
    # Ask before the review
    , {gate: check, text: 'Ready?'},
    {stage: review, arms: [reviewer], on_fail: {back_to: write, max: 2}}
    # More stages can go here
] # the whole loop
# How much you learn
learning: full
";

const SPREAD_HEAD: &str = "# Our loop\nname: careful\nstages: # in order\n";
const SPREAD_READ: &str =
    "    # Read first\n    # both read\n    - stage: read\n      arms: [reader, researcher]\n";
const SPREAD_WRITE: &str = "    # One writer\n    # builds it\n    # only one\n    - stage: write\n      arms: [writer]\n      per: repo\n";
const SPREAD_GATE: &str = "    # Ask before the review\n    - gate: check\n      text: Ready?\n";
const SPREAD_REVIEW: &str = "    - stage: review\n      arms: [reviewer]\n      on_fail:\n          back_to: write\n          max: 2\n";
const SPREAD_TAIL: &str =
    "    # More stages can go here\n    # the whole loop\n# How much you learn\nlearning: full\n";

fn spread(entries: &[&str]) -> String {
    format!("{SPREAD_HEAD}{}{SPREAD_TAIL}", entries.concat())
}

#[test]
fn a_list_spread_over_lines_keeps_every_comment() {
    let after = made(SPREAD, with_one_more_arm(SPREAD, 3, "skeptic"));
    let review = SPREAD_REVIEW.replace("[reviewer]", "[reviewer, skeptic]");
    assert_eq!(
        after,
        spread(&[SPREAD_READ, SPREAD_WRITE, SPREAD_GATE, &review])
    );
}

#[test]
fn a_stage_of_a_spread_list_moves_and_goes_with_its_comments() {
    let moved = made(SPREAD, LoopChange::Move { from: 0, to: 1 });
    assert_eq!(
        moved,
        spread(&[SPREAD_WRITE, SPREAD_READ, SPREAD_GATE, SPREAD_REVIEW])
    );
    let gone = made(SPREAD, LoopChange::Remove { at: 0 });
    assert_eq!(gone, spread(&[SPREAD_WRITE, SPREAD_GATE, SPREAD_REVIEW]));
    let added = made(
        SPREAD,
        LoopChange::Add {
            at: 4,
            entry: LoopEntry::PlanGate,
        },
    );
    let plan = "    - gate: plan\n";
    assert_eq!(
        added,
        spread(&[SPREAD_READ, SPREAD_WRITE, SPREAD_GATE, SPREAD_REVIEW, plan])
    );
}

#[test]
fn a_comment_after_the_list_stays_on_the_line_of_stages() {
    let text = "name: careful\nstages: [{stage: keep}, {gate: plan}]   # short\n";
    assert_eq!(
        made(text, LoopChange::Move { from: 1, to: 0 }),
        "name: careful\nstages: # short\n    - gate: plan\n    - stage: keep\n"
    );
}

#[test]
fn the_list_can_start_on_the_line_under_stages() {
    let text =
        "name: careful\nstages: # mine\n  # first\n  [\n    {stage: keep},\n    gate: plan,\n  ]\n";
    assert_eq!(
        made(text, LoopChange::Remove { at: 1 }),
        "name: careful\nstages: # mine\n    # first\n    - stage: keep\n"
    );
}

#[test]
fn quoted_text_keeps_the_signs_that_would_end_it() {
    let text = "name: careful\nstages: [{\"stage\":\"predict\", \"question\":\"a, b] c} # d: e\"}, {stage: 'read', arms: [\"reader\", 'researcher'], prompt: 'Read the user''s \"notes\", then: [all] # of them', model: {name: \"x, \\\"y]\\\" # z\"}}, {stage: write, arms: [writer], prompt: Don't stop at C# or \"here}, {gate: check, text: \"} ] , # :\"}] # done\n";
    let after = made(text, with_one_more_arm(text, 2, "tester"));
    assert!(after.starts_with("name: careful\nstages: # done\n    - stage: predict\n"));
    assert_eq!(after.matches('#').count(), text.matches('#').count());
}

#[test]
fn a_name_that_yaml_reads_as_something_else_keeps_its_quotes() {
    let text = "name: careful\nstages: [{stage: \"true\", arms: [\"null\", '2']}]\n";
    assert_eq!(
        made(text, with_one_more_arm(text, 0, "reader")),
        "name: careful\nstages:\n    - stage: \"true\"\n      arms: [\"null\", \"2\", reader]\n"
    );
}

#[test]
fn an_empty_list_says_the_loop_needs_stages() {
    let needs_stages = "The loop needs stages: a list with one stage or more.";
    let add = LoopChange::Add {
        at: 0,
        entry: LoopEntry::PlanGate,
    };
    assert_eq!(mistake("name: careful\nstages: []\n", add), needs_stages);
    let only = "name: careful\nstages: [{stage: keep}]\n";
    assert_eq!(mistake(only, LoopChange::Remove { at: 0 }), needs_stages);
}

#[test]
fn a_stage_that_another_one_points_to_stays() {
    let no_write = "No earlier stage with arms is named write.";
    let mut write = stage_of(ONE_LINE, 0);
    write.name = "build".to_string();
    assert_eq!(mistake(ONE_LINE, set(0, write)), no_write);
    assert_eq!(mistake(ONE_LINE, LoopChange::Remove { at: 0 }), no_write);
    let later = LoopChange::Move { from: 0, to: 1 };
    assert_eq!(mistake(ONE_LINE, later), no_write);
}

#[test]
fn a_list_that_shares_a_value_cant_change() {
    for text in [
        "name: careful\nstages: [{stage: read, arms: &who [reader]}, {stage: write, arms: *who}]\n",
        "name: careful\nstages: [&last {stage: keep}]\n",
        "name: careful\nstages: [{stage: read, arms: !!seq [reader]}, {stage: keep}]\n",
    ] {
        let add = LoopChange::Add {
            at: 0,
            entry: LoopEntry::PlanGate,
        };
        assert_eq!(
            changed(path(), text, &add),
            Err(CantChange::ReadsBackWrong),
            "{text}"
        );
    }
}

#[test]
fn a_file_with_two_kinds_of_line_end_keeps_the_one_it_has() {
    let windows = |text: &str| text.replace('\n', "\r\n");
    for text in [ONE_LINE, SPREAD, CAREFUL] {
        let change = with_one_more_arm(text, 0, "tester");
        let after = made(text, change.clone());
        assert_eq!(made(&windows(text), change), windows(&after));
    }
}

#[test]
fn tabs_and_odd_indents_in_the_brackets_go_away() {
    let text = "name: careful\nstages:\t[\t# tabs\n \t\t{stage: write,\n  \t arms:\t[writer]},\t# one\n          {stage: keep}\n ]\nlearning: full\n";
    assert_eq!(
        made(text, LoopChange::Move { from: 1, to: 0 }),
        "name: careful\nstages: # tabs\n    - stage: keep\n    # one\n    - stage: write\n      arms: [writer]\nlearning: full\n"
    );
}

#[test]
fn the_lines_after_the_list_stay_as_they_are() {
    let after_the_list =
        "        # deeper than a stage\n\n      # not as deep\nlearning: full\n...\n";
    let text = format!(
        "---\nname: careful\nstages: [{{stage: write, arms: [writer]}}, {{stage: keep}}]\n{after_the_list}"
    );
    assert_eq!(
        made(&text, LoopChange::Remove { at: 1 }),
        format!("---\nname: careful\nstages:\n{WRITE}{after_the_list}")
    );
}

#[test]
fn every_change_to_a_shipped_loop_in_brackets_reads_right() {
    for (file, text) in LOOP_FILES {
        let path = Path::new(file);
        let value: Value = yaml::parse(path, text).unwrap();
        let head = &text[..text.find("\nstages:").unwrap()];
        let in_brackets = format!("{head}\nstages: {}\n", value["stages"]);
        let before = parse(path, &in_brackets).unwrap().fields;
        assert_eq!(before, parse(path, text).unwrap().fields, "{file}");
        let last = before.entries.len() - 1;
        let add = LoopChange::Add {
            at: last,
            entry: gate("Go on?"),
        };
        let mut changes = vec![add];
        for (at, entry) in before.entries.iter().enumerate() {
            changes.push(LoopChange::Remove { at });
            changes.push(LoopChange::Move { from: at, to: 0 });
            if let LoopEntry::Stage(stage) = entry
                && !stage.arms.is_empty()
            {
                let mut stage = stage.clone();
                stage.arms.push("migrator".to_string());
                changes.push(set(at, stage));
            }
        }
        for change in changes {
            let wanted = change.applied_to(&before).unwrap();
            let in_block = changed(path, text, &change);
            match changed(path, &in_brackets, &change) {
                Ok(after) => assert_eq!(parse(path, &after).unwrap().fields, wanted),
                Err(why) => assert_eq!(in_block, Err(why), "{file} {change:?}"),
            }
        }
    }
}
