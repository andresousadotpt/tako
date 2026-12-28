use std::time::Duration;

use serde_json::{Value, json};
use tako_integration::loops::{Actor, HOME, LoopTest, call, turn};
use tako_protocol::guess::{AnswerWith, GuessAnswer, GuessReply, GuessState, TaskAnswerParams};
use tako_protocol::task::{CompareOutcome, Confidence, LoopRunState, Task};
use tako_protocol::types::WaitsFor;
use takod::CoachTimes;

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");
const SHIP: &str = "name: ship\nintent: feature\nstages:\n    - stage: read\n      arms: [reader]\n    - stage: predict\n    - stage: write\n      arms: [writer]\n    - stage: compare\n    - stage: keep\n";
const WRITES: &str = "    - write: { path: README.md, text: \"# api\\n\\nNow with retry.\\n\" }\n";
const HANGS: &str = "    - expect: session/prompt\n    - wait_for_cancel\n";
const WHERE: &str = "Where will the retry go?";
const WHICH_FILES: &str = "Which files will this touch?";
const SOON: CoachTimes = CoachTimes {
    for_a_question: Duration::from_secs(20),
    for_a_verdict: Duration::from_millis(300),
};

fn asks() -> String {
    let question = json!({
        "text": WHERE,
        "choices": ["In push()", "In pull()", "In both"],
        "ability": "understanding",
    });
    turn(&call("question_ask", question), "I asked.")
}

fn judges(guess: Value) -> String {
    let verdict = json!({
        "guess": guess,
        "result": [
            { "text": "push()", "surprise": false },
            { "text": "a key per batch", "surprise": true },
        ],
        "why": "A retry can send the same write twice.",
        "follow_up": "Why does a retry need a key?",
        "pins": [{ "kind": "surprise", "path": "README.md", "line": 3 }],
    });
    turn(&call("guess_judge", verdict), "I compared them.")
}

fn writes() -> String {
    turn(WRITES, "Added retry.")
}

fn start(times: CoachTimes, coach: &str) -> LoopTest {
    start_with(times, &writes(), coach)
}

fn start_with(times: CoachTimes, writer: &str, coach: &str) -> LoopTest {
    let reads = turn("", "The client has no retry.");
    let actor = |name, fields, turns| Actor {
        name,
        fields,
        turns,
    };
    let actors = [
        actor("reader", "tools: [read]", reads.as_str()),
        actor("writer", "tools: [read, edit]", writer),
        actor("coach", "tools: [read]", coach),
    ];
    let test = LoopTest::prepare_with(times, FAKE_AGENT, SHIP, &actors);
    test.arms.start("reader", "/ship Add retry.");
    test
}

fn until_asked(test: &LoopTest) -> String {
    let task = test.until_task(|task| task.open_guess().is_some());
    task.guess.unwrap().question
}

fn start_and_wait_for_the_question(times: CoachTimes, coach: &str) -> LoopTest {
    let writes_later = format!("    - wait_for_file: \"{HOME}/asked\"\n{WRITES}");
    let test = start_with(times, &turn(&writes_later, "Added retry."), coach);
    assert_eq!(until_asked(&test), WHERE);
    std::fs::write(test.home.path().join("asked"), "").unwrap();
    test
}

fn reply(test: &LoopTest, reply: GuessReply) {
    let params = TaskAnswerParams {
        session: test.arms.session.clone(),
        task: test.task().task,
        reply,
        seconds: 9,
    };
    test.arms.app.answer_guess(&params).unwrap();
}

fn in_push() -> GuessReply {
    GuessReply::Guess {
        answer: GuessAnswer::Choice { choice: 0 },
        confidence: Confidence::FairlySure,
    }
}

fn is_done(task: &Task) -> bool {
    let run = task.run.as_ref();
    run.is_some_and(|run| run.state == LoopRunState::Done)
}

fn compared(test: &LoopTest) -> Task {
    test.until_task(|task| !task.compares.is_empty())
}

fn events(test: &LoopTest) -> String {
    let mut found = String::new();
    let mut folders = vec![test.home.path().join("learner")];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                folders.push(path);
            } else if path.ends_with("events.jsonl") {
                found.push_str(&std::fs::read_to_string(path).unwrap());
            }
        }
    }
    found
}

#[test]
fn the_coach_asks_one_question_and_checks_your_guess() {
    let coach = asks() + &judges(json!([{ "text": "Only in push()", "right": true }]));
    let test = start_and_wait_for_the_question(CoachTimes::default(), &coach);
    let guess = test.task().guess.unwrap();
    let AnswerWith::Choice { choices } = &guess.answer_with else {
        panic!("the Coach's question has choices: {guess:?}");
    };
    assert_eq!(choices.len(), 3);
    let asked = &test.prompts("coach")[0];
    assert!(asked.contains("The client has no retry."), "{asked}");

    let task = test.until_task(is_done);
    let stages = &task.run.as_ref().unwrap().stages;
    let mut arms = stages.iter().flat_map(|stage| &stage.arms);
    assert!(arms.all(|arm| arm.name != "coach"));
    let sessions = test.arms.app.list_sessions().unwrap().sessions;
    assert_eq!(sessions[0].waits_for, Some(WaitsFor::Guess));

    reply(&test, in_push());
    let compare = compared(&test).compares.remove(0);
    assert_eq!(compare.outcome(), CompareOutcome::Close);
    assert_eq!(compare.question, WHERE);
    assert_eq!(compare.confidence, Some(Confidence::FairlySure));
    assert_eq!(compare.by.name, "writer");
    assert_eq!(compare.pins[0].text, "Now with retry.");
    let told = &test.prompts("coach")[1];
    assert!(
        told.contains("In push()\n\nThe user was fairly sure."),
        "{told}"
    );
    assert!(told.contains("changes.diff"), "{told}");
}

#[test]
fn with_no_guess_the_coach_still_says_why() {
    let coach = asks() + &judges(json!([]));
    let test = start_and_wait_for_the_question(CoachTimes::default(), &coach);
    reply(&test, GuessReply::DontKnow);
    let compare = compared(&test).compares.remove(0);
    assert_eq!(compare.outcome(), CompareOutcome::Gap);
    assert_eq!(compare.why, "A retry can send the same write twice.");
}

#[test]
fn a_coach_with_no_question_leaves_you_the_one_about_files() {
    let test = start(CoachTimes::default(), &turn("", "Nothing to ask."));
    assert_eq!(until_asked(&test), WHICH_FILES);
}

#[test]
fn a_coach_that_takes_too_long_leaves_you_the_one_about_files() {
    let times = CoachTimes {
        for_a_question: Duration::from_millis(300),
        ..CoachTimes::default()
    };
    let test = start(times, HANGS);
    assert_eq!(until_asked(&test), WHICH_FILES);
    test.until_task(is_done);
}

#[test]
fn a_guess_that_nobody_checked_counts_for_nothing() {
    let no_verdict = asks() + &turn("", "I can't tell.");
    let too_late = asks() + HANGS;
    for (times, coach) in [(CoachTimes::default(), no_verdict), (SOON, too_late)] {
        let test = start_and_wait_for_the_question(times, &coach);
        reply(&test, in_push());
        let compare = compared(&test).compares.remove(0);
        assert_eq!(compare.outcome(), CompareOutcome::NotChecked);
        assert_eq!(compare.guess[0].text, "In push()");
        assert_eq!(compare.result[0].text, "README.md");
        assert_eq!(compare.surprises(), 0);
        assert!(!events(&test).contains("answered"), "{}", events(&test));
    }
}

#[test]
fn a_loop_that_ends_doesnt_wait_for_the_coach() {
    let test = start(CoachTimes::default(), HANGS);
    let task = test.until_task(is_done);
    assert_eq!(task.guess.unwrap().question, WHICH_FILES);
}

#[test]
fn a_restart_doesnt_wait_for_the_coach() {
    let test = start_with(CoachTimes::default(), HANGS, HANGS);
    test.until_prompted("coach");
    test.until_prompted("writer");
    let task = test.task();
    let guess = task.guess.as_ref().unwrap();
    assert_eq!(guess.state, GuessState::Coming);
    assert!(task.hides(&test.arm_of("writer")));
    let test = test.restart_takod("coach", "");
    assert_eq!(until_asked(&test), WHICH_FILES);
}

#[test]
fn a_restart_while_the_coach_checks_shows_both_sides() {
    let coach = asks() + HANGS;
    let test = start_and_wait_for_the_question(CoachTimes::default(), &coach);
    test.until_task(is_done);
    reply(&test, in_push());
    test.until_run_has("part: judges");
    let test = test.restart_takod("coach", "");
    let compare = compared(&test).compares.remove(0);
    assert_eq!(compare.outcome(), CompareOutcome::NotChecked);
}
