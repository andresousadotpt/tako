use std::fs;
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tako_integration::WAIT;
use tako_integration::arms::rpc_error;
use tako_integration::loops::{Actor, LoopTest, call, turn};
use tako_protocol::blank::{Blank, BlankReply, BlankState, TaskBlankParams};
use tako_protocol::client::CallError;
use tako_protocol::learner::LearnerReadParams;
use tako_protocol::task::{LoopRunState, Task};
use tako_protocol::types::Empty;

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");
const SHIP: &str = "name: ship\nintent: feature\nstages:\n    - stage: predict\n    - stage: write\n      arms: [writer]\n    - stage: test\n      arms: [tester]\n    - stage: compare\n    - stage: keep\n";
const FILE: &str = "retry.ts";
const NAME: &str = "giveUp(error, tries)";
const DECIDE: &str = "When does the client stop trying? You decide.";
const POLL: Duration = Duration::from_millis(20);

fn leaves(line: u32) -> String {
    leaves_or_fails(line, None)
}

fn leaves_or_fails(line: u32, error: Option<&str>) -> String {
    calls_blank_leave(&json!({ "line": line }), error)
}

fn calls_blank_leave(own: &Value, error: Option<&str>) -> String {
    let text = "send(batch)\\nfunction giveUp(error, tries) {\\n  return false\\n}\\n";
    let write = format!("    - write: {{ path: {FILE}, text: \"{text}\" }}\n");
    let mut blank = json!({ "file": FILE, "line": 2, "name": NAME, "decide": DECIDE });
    let own = own.as_object().unwrap().clone();
    blank.as_object_mut().unwrap().extend(own);
    let mut leave = json!({ "name": "blank_leave", "arguments": blank });
    if let Some(error) = error {
        leave["says"] = json!(error);
    }
    let step = format!("{write}    - call_tool: {leave}\n");
    turn(&step, "I left giveUp().")
}

fn answers(is_right: bool, why: &str) -> String {
    turn(
        &call("answer_check", json!({ "right": is_right, "why": why })),
        "I checked it.",
    )
}

fn said(summary: &str) -> String {
    turn("", summary)
}

fn start(learning: &str, writer: &str, coach: &str) -> LoopTest {
    start_after("", learning, writer, coach)
}

fn of_an_earlier_task(at: usize, kind: &str) -> String {
    let event = json!({
        "at": format!("2020-01-01T10:00:{at:02}Z"),
        "kind": kind,
        "question": "blank",
        "session": "earlier",
        "task": format!("task-{at}"),
    });
    format!("{event}\n")
}

fn skipped(times: usize) -> String {
    let skip = |at| of_an_earlier_task(at, "skipped");
    (1..=times).map(skip).collect()
}

fn start_after(log: &str, learning: &str, writer: &str, coach: &str) -> LoopTest {
    let actor = |name, fields, turns| Actor {
        name,
        fields,
        turns,
    };
    let tester = said("It works.");
    let coach = said("Nothing to ask.") + coach;
    let actors = [
        actor("writer", "tools: [read, edit]", writer),
        actor("tester", "tools: [read]", &tester),
        actor("coach", "tools: [read]", &coach),
    ];
    let test = LoopTest::prepare(FAKE_AGENT, &format!("{SHIP}{learning}"), &actors);
    let test = if log.is_empty() {
        test
    } else {
        let folder = test.home.path().join("learner");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("events.jsonl"), log).unwrap();
        let test = test.restart_takod("writer", "");
        test.set_turns("writer", writer);
        test
    };
    you_read_the_file(&test);
    test.arms.start("writer", "/ship Add retry.");
    test
}

fn you_read_the_file(test: &LoopTest) {
    let started = Instant::now();
    let repo = loop {
        if let Some(listed) = test.arms.app.list_repos().unwrap().repos.pop() {
            break listed.repo;
        }
        assert!(started.elapsed() < WAIT, "the repo has no ID");
        thread::sleep(POLL);
    };
    let params = LearnerReadParams {
        session: test.arms.session.clone(),
        repo,
        path: "README.md".to_string(),
    };
    test.arms.app.learner_read(&params).unwrap();
}

fn until_blank(test: &LoopTest, is_so: impl Fn(&BlankState) -> bool) -> Blank {
    let is_so = |task: &Task| task.blank.as_ref().is_some_and(|blank| is_so(&blank.state));
    test.until_task(is_so).blank.unwrap()
}

fn until_the_loop(test: &LoopTest, state: LoopRunState) -> Task {
    test.until_task(|task| task.run.as_ref().is_some_and(|run| run.state == state))
}

fn reply(test: &LoopTest, reply: BlankReply) -> Result<Empty, CallError> {
    test.arms.app.answer_blank(&TaskBlankParams {
        session: test.arms.session.clone(),
        task: test.task().task,
        reply,
    })
}

fn your_file(test: &LoopTest) -> PathBuf {
    let arms = test.arms.app.get_session(&test.arms.session).unwrap().arms;
    let worktree = arms.into_iter().find_map(|arm| arm.worktree).unwrap();
    worktree.join(FILE)
}

#[test]
fn the_loop_waits_until_you_write_your_part() {
    let coach = answers(true, "Two people would stop at different times.")
        + &answers(true, "A wrong password never works on the second try.");
    let test = start("learning: full\n", &leaves(2), &coach);
    let blank = until_blank(&test, |state| *state == BlankState::Open);
    assert_eq!((blank.name.as_str(), blank.decide.as_str()), (NAME, DECIDE));
    until_the_loop(&test, LoopRunState::WaitsForYourPart);
    assert!(test.prompts("tester").is_empty());
    let first = &test.prompts("writer")[0];
    assert!(first.contains("one function or one test"), "{first}");

    let unchanged = rpc_error(reply(&test, BlankReply::Done));
    assert!(unchanged.message.contains("didn't change"), "{unchanged:?}");
    fs::write(your_file(&test), "function giveUp() { return true }\n").unwrap();
    reply(&test, BlankReply::Done).unwrap();

    test.until_prompted("tester");
    until_blank(
        &test,
        |state| matches!(state, BlankState::Done { check: Some(check) } if check.is_right),
    );
    let events = test.until_answered();
    assert!(events.contains("\"question\":\"blank\""), "{events}");
    assert!(reply(&test, BlankReply::HandBack).is_err());
}

#[test]
fn the_writer_writes_a_part_you_hand_back() {
    let writer = leaves(2) + &said("I wrote giveUp().");
    let test = start("learning: full\n", &writer, &answers(true, "It's real."));
    until_the_loop(&test, LoopRunState::WaitsForYourPart);
    until_blank(&test, |state| *state == BlankState::Open);

    reply(&test, BlankReply::HandBack).unwrap();

    test.until_prompted("tester");
    let told = &test.prompts("writer")[1];
    assert!(told.contains("handed `giveUp(error, tries)`"), "{told}");
    assert_eq!(test.task().blank.unwrap().state, BlankState::HandedBack);
    let events = test.learner_events();
    assert!(events.contains("-blank\""), "{events}");
    assert!(events.contains("\"how\":\"handed_back\""), "{events}");
}

#[test]
fn a_part_with_no_decision_goes_back_to_the_writer() {
    let writer = leaves(2) + &said("I wrote it myself.");
    let coach = answers(false, "Anyone would type the same code.");
    let test = start("learning: full\n", &writer, &coach);

    until_blank(&test, |state| *state == BlankState::Refused);
    test.until_prompted("tester");

    let told = &test.prompts("writer")[1];
    assert!(told.contains("Anyone would type the same code."), "{told}");
    assert_eq!(test.task().blank.unwrap().state, BlankState::Refused);
    assert!(!test.learner_events().contains("-blank"));
}

#[test]
fn a_part_that_isnt_on_its_line_is_an_error_for_the_writer() {
    let error = "Line 1 of retry.ts doesn't have giveUp(error, tries).";
    let writer = leaves_or_fails(1, Some(error));
    let test = start("learning: full\n", &writer, "");
    test.until_prompted("tester");
    assert_eq!(test.task().blank, None);
}

#[test]
fn on_balanced_the_writer_writes_everything() {
    let writer = leaves_or_fails(2, Some("This tool isn't for your part of the loop."));
    let test = start("", &writer, "");
    test.until_prompted("tester");
    assert_eq!(test.task().blank, None);
    assert!(!test.prompts("writer")[0].contains("Leave one part"));
}

#[test]
fn your_part_is_still_yours_after_a_restart() {
    let test = start("learning: full\n", &leaves(2), &answers(true, "It's real."));
    until_the_loop(&test, LoopRunState::WaitsForYourPart);
    until_blank(&test, |state| *state == BlankState::Open);

    let test = test.restart_takod("writer", &said("I wrote giveUp()."));

    until_the_loop(&test, LoopRunState::WaitsForYourPart);
    reply(&test, BlankReply::HandBack).unwrap();
    test.until_prompted("tester");
}

#[test]
fn after_many_skips_the_writer_leaves_you_one_line() {
    let writer = calls_blank_leave(&json!({ "only_line": 3 }), None) + &said("I wrote it.");
    let coach = answers(true, "It's real.");
    let test = start_after(&skipped(6), "learning: full\n", &writer, &coach);
    until_the_loop(&test, LoopRunState::WaitsForYourPart);
    let blank = until_blank(&test, |state| *state == BlankState::Open);
    assert_eq!((blank.line, blank.only_line), (2, Some(3)));
    let told = &test.prompts("writer")[0];
    assert!(told.contains("one line inside a function"), "{told}");

    reply(&test, BlankReply::HandBack).unwrap();

    test.until_prompted("tester");
    let told = &test.prompts("writer")[1];
    assert!(told.contains("handed line 3 of `giveUp("), "{told}");
}

#[test]
fn one_line_is_inside_the_function_and_only_after_many_skips() {
    for (skips, only_line, error) in [
        (6, json!({}), "Name it in only_line."),
        (6, json!({ "only_line": 1 }), "Line 1 isn't inside"),
        (6, json!({ "only_line": 2 }), "Line 2 isn't inside"),
        (0, json!({ "only_line": 3 }), "Leave out only_line."),
    ] {
        let writer = calls_blank_leave(&only_line, Some(error));
        let test = start_after(&skipped(skips), "learning: full\n", &writer, "");
        test.until_prompted("tester");
        assert_eq!(test.task().blank, None, "{error}");
    }
}

#[test]
fn after_more_skips_the_writer_leaves_a_part_every_third_time() {
    let refused = leaves_or_fails(2, Some("This tool isn't for your part of the loop."));
    let test = start_after(&skipped(12), "learning: full\n", &refused, "");
    test.until_prompted("tester");
    assert_eq!(test.task().blank, None);
    assert!(!test.prompts("writer")[0].contains("Leave one part"));
    let events = test.learner_events();
    assert_eq!(events.matches("not_asked").count(), 1, "{events}");

    let twice = of_an_earlier_task(13, "not_asked") + &of_an_earlier_task(14, "not_asked");
    let writer = calls_blank_leave(&json!({ "only_line": 3 }), None);
    let coach = answers(true, "It's real.");
    let log = skipped(12) + &twice;
    let test = start_after(&log, "learning: full\n", &writer, &coach);
    until_blank(&test, |state| *state == BlankState::Open);
}
