use std::fs;
use std::time::Duration;

use serde_json::json;
use tako_integration::git::repo_with_readme;
use tako_integration::lessons;
use tako_integration::loops::{Actor, LoopTest, call, turn};
use tako_protocol::explain::{ExplainBack, ExplainReply, ExplainState, TaskExplainParams};
use tako_protocol::guess::{GuessReply, TaskAnswerParams};
use tako_protocol::retro::RetroReply;
use tako_protocol::task::{LoopRunState, Task};
use takod::CoachTimes;

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");
const SHIP: &str = "name: ship\nintent: feature\nstages:\n    - stage: predict\n    - stage: write\n      arms: [writer]\n    - stage: compare\n    - stage: keep\n";
const LOGIN: &str = "login.ts";
const WHY: &str = "Why can't a login be sent twice now?";
const WHY_ITS_SAFE: &str = "Why is this safe?";
const WAITS: &str = "The client waits before it tries again.";
const HANGS: &str = "    - expect: session/prompt\n    - wait_for_cancel\n";

fn writes(path: &str) -> String {
    let write = format!("    - write: {{ path: {path}, text: \"send(key)\\nsave(key)\\n\" }}\n");
    turn(&write, "A login has a key.")
}

fn asks_why() -> String {
    call(
        "question_ask",
        json!({ "text": WHY, "ability": "understanding" }),
    )
}

fn answers(is_right: bool, why: &str) -> String {
    let at = json!({ "path": LOGIN, "line": 2 });
    let answer = json!({ "right": is_right, "why": why, "at": at });
    turn(&call("answer_check", answer), "I checked it.")
}

fn actors<'a>(writer: &'a str, coach: &'a str) -> [Actor<'a>; 2] {
    let actor = |name, fields, turns| Actor {
        name,
        fields,
        turns,
    };
    [
        actor("writer", "tools: [read, edit]", writer),
        actor("coach", "tools: [read]", coach),
    ]
}

fn start(times: CoachTimes, path: &str, coach: &str) -> LoopTest {
    let test = LoopTest::prepare_with(times, FAKE_AGENT, SHIP, &actors(&writes(path), coach));
    test.arms.start("writer", "/ship Give each request a key.");
    test
}

fn nothing_to_ask() -> String {
    turn("", "Nothing to ask.")
}

fn is_done(task: &Task) -> bool {
    let run = task.run.as_ref();
    run.is_some_and(|run| run.state == LoopRunState::Done)
}

fn until_explain(test: &LoopTest, is_so: impl Fn(&ExplainBack) -> bool) -> ExplainBack {
    let task = test.until_task(|task| task.explain.as_ref().is_some_and(&is_so));
    task.explain.unwrap()
}

fn until_asked(test: &LoopTest) {
    until_explain(test, |explain| explain.question == WHY);
}

fn reply(test: &LoopTest, reply: ExplainReply) {
    let params = TaskExplainParams {
        session: test.arms.session.clone(),
        task: test.task().task,
        reply,
        seconds: 14,
    };
    test.arms.app.explain_back(&params).unwrap();
}

fn check(test: &LoopTest, text: &str) {
    let text = text.to_string();
    reply(test, ExplainReply::Check { text });
}

#[test]
fn one_sentence_gets_one_gap_and_a_second_try() {
    let coach = nothing_to_ask()
        + &turn(&asks_why(), "I asked.")
        + &answers(false, "Waiting makes it rarer, not impossible.")
        + &answers(true, "The key makes a second login do nothing.");
    let test = start(CoachTimes::default(), LOGIN, &coach);
    until_asked(&test);
    let ready = test.task().explain.unwrap();
    assert_eq!(ready.state, ExplainState::Ready);
    assert_eq!(ready.about.unwrap().path, LOGIN);

    reply(&test, ExplainReply::Ask);
    assert_eq!(test.task().explain.unwrap().state, ExplainState::Open);
    check(&test, WAITS);
    let gap = until_explain(&test, |explain| {
        matches!(explain.state, ExplainState::OneGap { .. })
    });
    let ExplainState::OneGap {
        at, can_try_again, ..
    } = gap.state
    else {
        unreachable!()
    };
    assert!(can_try_again);
    assert_eq!(at.unwrap().line, 2);
    let told = &test.prompts("coach")[2];
    assert!(told.contains(WAITS) && told.contains(WHY), "{told}");

    check(&test, "The server saves the key of each login.");
    until_explain(&test, |explain| {
        matches!(explain.state, ExplainState::Right { .. })
    });
    let events = test.learner_events();
    assert!(events.contains("explain_back"), "{events}");
    assert!(events.contains("\"outcome\":\"close\""), "{events}");
}

#[test]
fn a_learning_session_keeps_the_question_that_waits_for_a_pull_request() {
    let coach = nothing_to_ask() + &turn(&asks_why(), "I asked.");
    let (reader, writer) = (lessons::finds_the_idea(), writes(LOGIN));
    let actors = lessons::actors(&reader, &writer, &coach);
    let test = LoopTest::prepare(FAKE_AGENT, SHIP, &actors);
    test.arms.start("writer", "/ship Give each request a key.");
    until_asked(&test);
    let loops = test.home.path().join("loops");
    let teaches = lessons::learning().replace("name: ship", "name: teach");
    fs::write(loops.join("teach.yaml"), teaches).unwrap();
    test.set_turns("writer", &turn("", "Nothing to leave."));
    test.set_turns("coach", &lessons::asks(&lessons::in_the_readme()));
    lessons::learn(&test, &["README.md"]);
    lessons::until_pretest(&test, lessons::is_asked);
    lessons::with_no_part(&test);
    let asked = lessons::until_the_idea(&test);
    assert_ne!(asked.question, WHY);

    lessons::explains(&test, ExplainReply::Skip).unwrap();

    lessons::until_the_close(&test);
    lessons::closes(&test, RetroReply::Skip).unwrap();
    lessons::until_done(&test);
    assert_eq!(test.task().explain.unwrap().question, WHY);
}

#[test]
fn the_coach_asks_why_right_after_its_verdict() {
    let guess = json!({
        "text": "Where does the key go?",
        "choices": ["In the login", "In the queue", "In both"],
        "ability": "understanding",
    });
    let verdict = json!({
        "guess": [],
        "result": [{ "text": "the login", "surprise": false }],
        "why": "The server sees the key first.",
    });
    let coach = turn(&call("question_ask", guess), "I asked.")
        + &turn(&(call("guess_judge", verdict) + &asks_why()), "I compared.");
    let test = start(CoachTimes::default(), LOGIN, &coach);
    test.until_task(|task| is_done(task) && task.open_guess().is_some());
    let params = TaskAnswerParams {
        session: test.arms.session.clone(),
        task: test.task().task,
        reply: GuessReply::DontKnow,
        seconds: 9,
    };
    test.until_task(|task| task.explain.is_some());
    test.arms.app.answer_guess(&params).unwrap();
    until_asked(&test);
    assert_eq!(test.prompts("coach").len(), 2);
}

#[test]
fn a_skip_is_learning_debt_and_the_question_is_closed() {
    let coach = nothing_to_ask() + &nothing_to_ask();
    let test = start(CoachTimes::default(), LOGIN, &coach);
    until_explain(&test, |explain| explain.question == WHY_ITS_SAFE);
    reply(&test, ExplainReply::Ask);
    reply(&test, ExplainReply::Skip);
    let owed = test.task().explain.unwrap();
    assert_eq!(owed.state, ExplainState::Owed { text: None });
    let events = test.learner_events();
    assert!(events.contains("-explain"), "{events}");
    let how = "\"how\":\"skipped\",\"seconds\":14";
    assert!(events.contains(how), "{events}");
}

#[test]
fn a_check_that_takes_too_long_keeps_your_sentence() {
    let times = CoachTimes {
        for_a_sentence: Duration::from_millis(300),
        ..CoachTimes::default()
    };
    let coach = nothing_to_ask() + &turn(&asks_why(), "I asked.") + HANGS;
    let test = start(times, LOGIN, &coach);
    until_asked(&test);
    reply(&test, ExplainReply::Ask);
    check(&test, WAITS);
    let owed = until_explain(&test, ExplainBack::is_over);
    let text = Some(WAITS.to_string());
    assert_eq!(owed.state, ExplainState::Owed { text });
    let events = test.learner_events();
    assert!(events.contains("\"how\":\"not_checked\""), "{events}");
}

#[test]
fn low_stakes_ask_for_no_sentence() {
    let test = start(CoachTimes::default(), "queue.ts", &nothing_to_ask());
    let task = test.until_task(is_done);
    assert_eq!(task.explain, None);
    let took = |task: &Task| task.run.as_ref().unwrap().took_seconds;
    let task = test.until_task(|task| took(task).is_some());
    assert_eq!(task.explain, None);
    assert!(!test.run_file().contains("has_an_explain_back"));
}

#[test]
fn a_new_task_keeps_the_question_you_didnt_see() {
    let coach = nothing_to_ask() + &turn(&asks_why(), "I asked.");
    let test = start(CoachTimes::default(), LOGIN, &coach);
    until_asked(&test);
    let first = test.task().task;
    test.arms.start("writer", "/ship Rename a file.");
    let task = test.until_task(|task| task.task != first);
    let kept = task.explain.unwrap();
    assert_eq!(
        (kept.question.as_str(), kept.state),
        (WHY, ExplainState::Ready)
    );
}

#[test]
fn a_folder_with_no_pr_opens_the_question_by_itself() {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("README.md"), "# api\n").unwrap();
    let coach = nothing_to_ask() + &turn(&asks_why(), "I asked.");
    let writer = writes(LOGIN);
    let actors = actors(&writer, &coach);
    let test = LoopTest::prepare_in(folder, CoachTimes::default(), FAKE_AGENT, SHIP, &actors);
    test.arms.start("writer", "/ship Give each request a key.");
    let open = until_explain(&test, |explain| explain.state == ExplainState::Open);
    assert_eq!(open.question, WHY);
}

#[test]
fn a_repo_has_a_pr_so_the_question_waits_for_the_button() {
    let repo = repo_with_readme("# api\n");
    let coach = nothing_to_ask() + &nothing_to_ask();
    let writer = writes(LOGIN);
    let actors = actors(&writer, &coach);
    let test = LoopTest::prepare_in(repo, CoachTimes::default(), FAKE_AGENT, SHIP, &actors);
    test.arms.start("writer", "/ship Give each request a key.");
    test.until_task(|task| task.explain.is_some());
    test.until_run_has("part: rests");
    let explain = test.task().explain.unwrap();
    assert_eq!(explain.state, ExplainState::Ready);
}
