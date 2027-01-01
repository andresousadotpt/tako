use super::*;

const CAREFUL: &str = "name: careful
shown_name: Careful
intent: feature
learning: full
model:
    name: sonnet
    effort: medium
stages:
    - stage: read
      arms: [reader, researcher]
    - stage: predict
    - stage: plan
      arms: [splitter]
    - gate: plan
    - stage: write
      arms: [writer]
      per: repo
    - stage: review
      model:
          name: opus
          effort: high
      arms: [reviewer, skeptic]
      on_fail:
          back_to: write
          max: 2
    - stage: compare
    - stage: keep
";

fn careful(text: &str) -> Result<Loop, FileError> {
    parse(Path::new("careful.yaml"), text)
}

fn mistake_in(text: &str) -> (Option<u64>, String) {
    let error = careful(text).unwrap_err();
    (error.line, error.message)
}

fn mistake_after_write(entry: &str) -> (Option<u64>, String) {
    mistake_in(&format!(
        "name: careful\nstages:\n    - stage: write\n      arms: [writer]\n{entry}"
    ))
}

#[test]
fn reads_the_example_of_adr_0024() {
    let read = careful(CAREFUL).unwrap();
    assert_eq!(read.fields.intent, Some(Intent::Feature));
    assert_eq!(read.fields.learning, LoopLearning::Full);
    assert_eq!(read.fields.entries.len(), 8);
    assert_eq!(read.fields.entries[3], LoopEntry::PlanGate);
    let stages: Vec<&LoopStage> = read.fields.stages().collect();
    assert_eq!(stages[3].runs, StageRuns::PerRepo);
    assert_eq!(stages[4].arms, ["reviewer", "skeptic"]);
    assert_eq!(
        stages[4].on_fail,
        Some(BackTo {
            stage: "write".to_string(),
            most_times: 2,
        })
    );
    let model = stages[4].model.as_ref().unwrap();
    assert_eq!(model.name.as_deref(), Some("opus"));
}

#[test]
fn a_check_gate_can_say_what_to_do() {
    let text = "name: careful\nstages:\n    - gate: check\n      text: Write the change, then press Continue.\n    - gate: check\n";
    let entries = careful(text).unwrap().fields.entries;
    let says = Some("Write the change, then press Continue.".to_string());
    assert_eq!(
        entries,
        [
            LoopEntry::CheckGate { text: says },
            LoopEntry::CheckGate { text: None }
        ]
    );
}

#[test]
fn a_mistake_at_the_top_has_its_line() {
    let stages = "stages: [{ stage: keep }]\n";
    for (field, says) in [
        ("intents: debug\n", "Did you mean \"intent\"?"),
        (
            "intent: bug\n",
            "\"bug\" doesn't fit intent. Use feature, debug,",
        ),
        ("learning: some\n", "Use auto, full, or none."),
        ("model: sonnet\n", "model must be a block"),
        ("shown_name: ''\n", "shown_name is empty"),
    ] {
        let (line, message) = mistake_in(&format!("name: careful\n{field}{stages}"));
        assert!(message.contains(says), "{field}: {message}");
        assert_eq!(line, Some(2), "{field}");
    }
}

#[test]
fn a_loop_needs_a_name_and_stages() {
    assert!(
        mistake_in("stages: [{ stage: keep }]\n")
            .1
            .contains("name: careful")
    );
    for text in ["name: careful\n", "name: careful\nstages: []\n"] {
        assert!(mistake_in(text).1.contains("needs stages"), "{text}");
    }
}

#[test]
fn a_mistake_in_an_entry_has_its_line() {
    for (entry, line, says) in [
        (
            "    - stage: test\n      arm: [tester]\n",
            6,
            "Did you mean \"arms\"?",
        ),
        ("    - stage: test\n", 5, "The test stage needs arms"),
        (
            "    - stage: write\n      arms: [writer]\n",
            5,
            "Two stages are named write",
        ),
        (
            "    - stage: keep\n      arms: [scribe]\n",
            6,
            "tako runs the keep stage itself",
        ),
        (
            "    - stage: test\n      arms: [tester, tester]\n",
            6,
            "twice",
        ),
        (
            "    - stage: test\n      arms: tester\n",
            6,
            "must be a list",
        ),
        (
            "    - stage: test\n      arms: [tester]\n      per: arm\n",
            7,
            "Use repo or step",
        ),
        ("    - gate: go\n", 5, "\"go\" isn't a gate"),
        (
            "    - gate: plan\n      text: Look\n",
            6,
            "Only a check gate",
        ),
        ("    - gate: plan\n      stage: test\n", 5, "not both"),
        ("    - arms: [tester]\n", 5, "needs a stage or a gate"),
        ("    - test\n", 5, "isn't an entry"),
    ] {
        let (found, message) = mistake_after_write(entry);
        assert!(message.contains(says), "{entry}: {message}");
        assert_eq!(found, Some(line), "{entry}");
    }
}

#[test]
fn work_goes_back_only_to_an_earlier_stage_with_arms() {
    for (on_fail, line, says) in [
        ("{ back_to: review, max: 2 }", 7, "No earlier stage"),
        ("{ back_to: predict, max: 2 }", 7, "No earlier stage"),
        ("{ back_to: write, max: 6 }", 7, "1 to 5"),
        ("{ back_to: write }", 7, "1 to 5"),
        ("{ max: 2 }", 7, "needs back_to"),
        ("write", 7, "must be a block"),
    ] {
        let entry =
            format!("    - stage: review\n      arms: [reviewer]\n      on_fail: {on_fail}\n");
        let (found, message) = mistake_after_write(&entry);
        assert!(message.contains(says), "{on_fail}: {message}");
        assert_eq!(found, Some(line), "{on_fail}");
    }
}

#[test]
fn a_stage_can_say_what_its_arms_do() {
    let read = careful(
        "name: careful\nstages:\n    - stage: plan\n      arms: [splitter]\n      prompt: |\n          Plan ideas.\n\n          Not the fix.\n",
    );
    let read = read.unwrap();
    let stage = read.fields.stages().next().unwrap();
    assert_eq!(stage.prompt.as_deref(), Some("Plan ideas.\n\nNot the fix."));
}

#[test]
fn an_empty_stage_prompt_is_a_mistake() {
    let message = "prompt must be text that says what the arms do in this stage.";
    for prompt in ["\"  \"", "[a]", "3"] {
        let entry = format!("    - stage: test\n      arms: [tester]\n      prompt: {prompt}\n");
        assert_eq!(
            mistake_after_write(&entry),
            (Some(7), message.to_string()),
            "{prompt}"
        );
    }
    let predict = "    - stage: predict\n      prompt: Guess.\n";
    assert!(
        mistake_after_write(predict)
            .1
            .contains("tako runs the predict stage itself")
    );
}

#[test]
fn only_predict_takes_a_question_of_its_own() {
    let asks = "    - stage: predict\n      question: What is slow?\n";
    let text = format!("name: ship\nstages:\n{asks}");
    let read = parse(Path::new("ship.yaml"), &text).unwrap();
    let question = read.fields.stages().next().unwrap().question.clone();
    assert_eq!(question.as_deref(), Some("What is slow?"));
    let elsewhere = text.replace("predict", "compare");
    assert!(parse(Path::new("ship.yaml"), &elsewhere).is_err());
    let empty = text.replace("What is slow?", "\"\"");
    assert!(parse(Path::new("ship.yaml"), &empty).is_err());
}

#[test]
fn a_stage_of_a_learning_session_has_arms_or_nothing() {
    for name in STAGES_OF_A_LEARNING_SESSION {
        let stages = |more: &str| format!("name: ship\nstages:\n    - stage: {name}\n{more}");
        let arms_of = |more: &str| {
            let read = parse(Path::new("ship.yaml"), &stages(more)).ok()?;
            Some(read.fields.stages().next()?.arms.clone())
        };
        assert_eq!(arms_of(""), Some(Vec::new()));
        assert_eq!(
            arms_of("      arms: [coach]\n"),
            Some(vec!["coach".to_string()])
        );
        assert_eq!(arms_of("      prompt: Ask.\n"), None);
    }
}
