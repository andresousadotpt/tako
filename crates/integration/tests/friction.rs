use std::time::Duration;

use serde_json::{Value, json};
use tako_integration::loops::{Actor, HOME, LoopTest, call, turn, two_steps};
use tako_protocol::arm_file::{ArmOffPlace, ArmSetOffParams};
use tako_protocol::evidence::EvidenceVerdict;
use tako_protocol::explain::{ExplainBack, ExplainReply, ExplainState, TaskExplainParams};
use tako_protocol::guess::{AnswerWith, GuessAnswer, GuessReply, GuessState, TaskAnswerParams};
use tako_protocol::task::{Compare, CompareOutcome, Confidence, LoopRunState, Task};
use takod::CoachTimes;

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");
const SHIP: &str = "name: ship\nintent: feature\nstages:\n    - stage: predict\n    - stage: write\n      arms: [writer]\n    - stage: compare\n    - stage: keep\n";
const DEBUG: &str = "name: ship\nintent: debug\nstages:\n    - stage: predict\n      question: What do you think the cause is?\n    - stage: plan\n      arms: [splitter]\n    - stage: try\n      arms: [tester]\n      per: step\n    - stage: compare\n    - stage: keep\n";
const CAUSE: &str = "What do you think the cause is?";
const CAUSES: [&str; 3] = ["The key has the locale", "The cache is off", "It expires"];
const API: &str = "Will this change the API?";
const WHICH_FILES: &str = "Which files will this touch?";
const LOGIN: &str = "login.ts";
const WHY: &str = "Why can't a login be sent twice now?";
const WHY_ITS_SAFE: &str = "Why is this safe?";
const RIGHT: &str = "The server saves the key of each login";
const WRONG: &str = "The client waits before it tries again";
const WHY_RIGHT: &str = "A second login with the key does nothing.";
const WHY_WRONG: &str = "Waiting makes it rarer, not impossible.";
const THOUGHT: &str = "Only the key one holds";
const HANGS: &str = "    - expect: session/prompt\n    - wait_for_cancel\n";

fn actor<'a>(name: &'a str, fields: &'a str, turns: &'a str) -> Actor<'a> {
    Actor {
        name,
        fields,
        turns,
    }
}

fn line(question: &str, at: usize, kind: &str) -> String {
    let debt = if kind == "skipped" {
        format!(",\"debt\":\"d{at}\"")
    } else {
        String::new()
    };
    format!(
        "{{\"at\":\"2020-01-01T10:00:{at:02}Z\",\"kind\":\"{kind}\",\"question\":\"{question}\"{debt},\"session\":\"earlier\",\"task\":\"task-{at}\"}}\n"
    )
}

fn skipped(question: &str, times: usize) -> String {
    (1..=times)
        .map(|at| line(question, at, "skipped"))
        .collect()
}

fn after(log: &str, test: LoopTest, coach: &str) -> LoopTest {
    let folder = test.home.path().join("learner");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("events.jsonl"), log).unwrap();
    let test = test.restart_takod("coach", "");
    test.set_turns("coach", coach);
    test
}

fn ships(log: &str, path: &str, coach: &str) -> LoopTest {
    ships_with(CoachTimes::default(), log, path, coach)
}

fn ships_with(times: CoachTimes, log: &str, path: &str, coach: &str) -> LoopTest {
    let write = format!("    - write: {{ path: {path}, text: \"send(key)\\nsave(key)\\n\" }}\n");
    let writer = turn(&write, "A login has a key.");
    let actors = [
        actor("writer", "tools: [read, edit]", &writer),
        actor("coach", "tools: [read]", coach),
    ];
    let test = LoopTest::prepare_with(times, FAKE_AGENT, SHIP, &actors);
    let test = after(log, test, coach);
    test.arms.start("writer", "/ship Give each request a key.");
    test
}

fn debugs(log: &str, coach: &str) -> LoopTest {
    debugs_with(log, &turn("", "I tested one idea."), coach)
}

fn debugs_with(log: &str, tests: &str, coach: &str) -> LoopTest {
    let waits = format!("session/prompt\n    - wait_for_file: \"{HOME}/asked\"\n");
    let splits = two_steps().replacen("session/prompt\n", &waits, 1);
    let actors = [
        actor("splitter", "tools: [read]\noutput: plan", &splits),
        actor("tester", "tools: [read]", tests),
        actor("coach", "tools: [read]", coach),
    ];
    let test = LoopTest::prepare(FAKE_AGENT, DEBUG, &actors);
    let test = after(log, test, coach);
    test.arms.start("splitter", "/ship The cache never hits.");
    test
}

fn finds(verdict: EvidenceVerdict) -> String {
    let evidence = json!({
        "verdict": verdict,
        "text": "The client sends the time zone with seconds.",
        "source": "README.md:1",
    });
    turn(&call("evidence_add", evidence), "I tested one idea.")
}

fn after_you_pick_a_cause(found: EvidenceVerdict) -> (LoopTest, Compare) {
    let verdict = judges(json!([{ "text": CAUSES[1], "right": false }]));
    let coach = turn(&gives(&CAUSES), "I asked.") + &turn(&verdict, "I compared.");
    let test = debugs_with(&skipped("hypothesis", 6), &finds(found), &coach);
    open_question(&test);
    answer(&test, picks(1));
    std::fs::write(test.home.path().join("asked"), "").unwrap();
    let mut task = test.until_task(|task| !task.compares.is_empty());
    let compare = task.compares.remove(0);
    (test, compare)
}

fn judges(guess: Value) -> String {
    let verdict = json!({
        "guess": guess,
        "result": [{ "text": "a key per login", "surprise": true }],
        "why": "The server sees the key first.",
    });
    call("guess_judge", verdict)
}

fn gives(choices: &[&str]) -> String {
    let question = json!({ "text": "Why?", "choices": choices, "ability": "understanding" });
    call("question_ask", question)
}

fn reason(text: &str, right: bool, why: &str) -> Value {
    json!({ "text": text, "right": right, "why": why, "path": LOGIN, "line": 2 })
}

fn reasons() -> Value {
    json!({
        "text": WHY,
        "ability": "understanding",
        "reasons": [
            reason(RIGHT, true, WHY_RIGHT),
            reason(WRONG, false, WHY_WRONG),
            reason("A login has a time limit now", false, "A limit stops no retry."),
        ],
    })
}

fn says(kind: &str, text: &str) -> String {
    format!(
        "    - send: {{ sessionUpdate: {kind}, content: {{ type: text, text: \"{text}\" }} }}\n"
    )
}

fn gives_reasons() -> String {
    let arguments = reasons();
    let shows = format!(
        "    - send: {{ sessionUpdate: tool_call, toolCallId: ask-1, title: question_ask, rawInput: {arguments} }}\n"
    );
    let done = format!(
        "    - send: {{ sessionUpdate: tool_call_update, toolCallId: ask-1, status: completed, rawOutput: {arguments} }}\n"
    );
    [
        says("agent_thought_chunk", THOUGHT),
        shows,
        call("question_ask", arguments),
        done,
        says("agent_message_chunk", THOUGHT),
    ]
    .concat()
}

fn nothing_to_ask() -> String {
    turn("", "Nothing to ask.")
}

fn open_question(test: &LoopTest) -> Task {
    test.until_task(|task| task.open_guess().is_some())
}

fn answer(test: &LoopTest, reply: GuessReply) {
    let params = TaskAnswerParams {
        session: test.arms.session.clone(),
        task: test.task().task,
        reply,
        seconds: 9,
    };
    test.arms.app.answer_guess(&params).unwrap();
}

fn picks(choice: usize) -> GuessReply {
    GuessReply::Guess {
        answer: GuessAnswer::Choice { choice },
        confidence: Confidence::FairlySure,
    }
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

fn until_explain(test: &LoopTest, is_so: impl Fn(&ExplainBack) -> bool) -> ExplainBack {
    let task = test.until_task(|task| task.explain.as_ref().is_some_and(&is_so));
    task.explain.unwrap()
}

fn has_reasons(explain: &ExplainBack) -> bool {
    !explain.reasons.is_empty()
}

fn pick(test: &LoopTest, explain: &ExplainBack, text: &str) {
    let choice = explain.reasons.iter().position(|own| own == text).unwrap();
    reply(test, ExplainReply::Pick { choice });
}

fn is_done(task: &Task) -> bool {
    let run = task.run.as_ref();
    run.is_some_and(|run| run.state == LoopRunState::Done)
}

fn everything_the_app_got(test: &LoopTest) -> String {
    let coach = test.arm_of("coach");
    let history = test.arms.app.arm_history(&coach).unwrap().updates;
    let mut got = serde_json::to_string(&history).unwrap();
    got += &serde_json::to_string(&test.task()).unwrap();
    let notifications = test.arms.app.notifications();
    while let Ok(notification) = notifications.recv_timeout(Duration::from_millis(500)) {
        got += &serde_json::to_string(&notification.params).unwrap();
    }
    got
}

#[test]
fn after_many_skips_the_guess_is_yes_or_no_and_needs_no_coach_to_ask() {
    let coach = turn(
        &judges(json!([{ "text": "No", "right": false }])),
        "Compared.",
    );
    let test = ships(&skipped("guess", 6), "queue.ts", &coach);
    let guess = open_question(&test).guess.unwrap();
    assert_eq!(guess.question, API);
    assert_eq!(guess.answer_with, AnswerWith::YesOrNo);
    assert_eq!(test.prompts("coach"), Vec::<String>::new());

    answer(&test, picks(1));
    let task = test.until_task(|task| !task.compares.is_empty());
    assert_eq!(task.compares[0].question, API);
    assert_eq!(task.compares[0].outcome(), CompareOutcome::Surprise);
    let told = &test.prompts("coach")[0];
    assert!(told.contains("No\n\nThe user was fairly sure."), "{told}");
    let events = test.until_answered();
    assert!(
        events.contains("\"kind\":\"answered\",\"question\":\"guess\""),
        "{events}"
    );
}

#[test]
fn after_more_skips_tako_leaves_the_guess_out_and_says_so_in_the_log() {
    let test = ships(&skipped("guess", 12), "queue.ts", &nothing_to_ask());
    let task = test.until_task(is_done);
    assert_eq!(task.guess, None);
    let events = test.learner_events();
    assert_eq!(events.matches("not_asked").count(), 1, "{events}");
    assert_eq!(test.prompts("coach"), Vec::<String>::new());
}

#[test]
fn every_third_time_tako_asks_again() {
    let log =
        skipped("guess", 12) + &line("guess", 13, "not_asked") + &line("guess", 14, "not_asked");
    let test = ships(&log, "queue.ts", &nothing_to_ask());
    assert_eq!(open_question(&test).guess.unwrap().question, API);
}

#[test]
fn a_hypothesis_you_skipped_often_gets_three_causes_to_pick_from() {
    let coach = turn(&gives(&CAUSES), "I asked.");
    let test = debugs(&skipped("hypothesis", 6), &coach);
    let guess = open_question(&test).guess.unwrap();
    assert_eq!(guess.question, CAUSE);
    let choices = CAUSES.map(str::to_string).to_vec();
    assert_eq!(guess.answer_with, AnswerWith::Choice { choices });
    assert_eq!(guess.found_by.as_deref(), Some("tester"));
    let told = &test.prompts("coach")[0];
    assert!(told.contains(CAUSE), "{told}");

    answer(&test, picks(1));
    std::fs::write(test.home.path().join("asked"), "").unwrap();
    let task = test.until_task(|task| {
        let plan = task.plan.as_ref();
        plan.is_some_and(|plan| plan.steps.len() == 3)
    });
    assert_eq!(task.plan.unwrap().steps[0].text, CAUSES[1]);
}

#[test]
fn with_no_cause_the_one_you_picked_counts_for_nothing() {
    let (test, compare) = after_you_pick_a_cause(EvidenceVerdict::Supports);
    assert_eq!(compare.outcome(), CompareOutcome::NotChecked);
    assert_eq!(compare.guess[0].text, CAUSES[1]);
    assert_eq!(compare.result[0].text, "No idea is proven yet.");
    assert_eq!(test.prompts("coach").len(), 1);
    assert!(!test.learner_events().contains("answered"));
}

#[test]
fn with_a_cause_the_coach_checks_the_one_you_picked() {
    let (test, compare) = after_you_pick_a_cause(EvidenceVerdict::Cause);
    assert_eq!(compare.outcome(), CompareOutcome::Surprise);
    assert_eq!(test.prompts("coach").len(), 2);
    assert!(test.until_answered().contains("hypothesis"));
}

#[test]
fn a_coach_that_cant_give_three_causes_leaves_you_your_own_words() {
    let two = json!({ "text": "Why?", "choices": ["One", "Two"], "ability": "debugging" });
    let tries = format!(
        "    - call_tool: {{ name: question_ask, arguments: {two}, says: Give 3 choices }}\n"
    );
    let test = debugs(&skipped("hypothesis", 6), &turn(&tries, "I can't."));
    let guess = open_question(&test).guess.unwrap();
    assert_eq!(
        (guess.question.as_str(), guess.state),
        (CAUSE, GuessState::Open)
    );
    assert_eq!(guess.answer_with, AnswerWith::Words);
    std::fs::write(test.home.path().join("asked"), "").unwrap();
}

#[test]
fn a_restart_while_the_coach_writes_the_causes_leaves_you_your_own_words() {
    let test = debugs(&skipped("hypothesis", 6), HANGS);
    test.until_prompted("coach");
    test.until_prompted("splitter");
    let guess = test.task().guess.unwrap();
    assert_eq!(guess.state, GuessState::Coming);
    let test = test.restart_takod("coach", "");
    let guess = open_question(&test).guess.unwrap();
    assert_eq!(
        (guess.question.as_str(), guess.answer_with),
        (CAUSE, AnswerWith::Words)
    );
}

#[test]
fn a_yes_or_no_question_is_still_there_after_a_restart() {
    let test = ships(&skipped("guess", 6), "queue.ts", &nothing_to_ask());
    open_question(&test);
    let test = test.restart_takod("coach", "");
    let guess = test.task().guess.unwrap();
    assert_eq!(
        (guess.answer_with, guess.state),
        (AnswerWith::YesOrNo, GuessState::Open)
    );
}

#[test]
fn with_the_coach_off_nobody_could_check_yes_or_no_so_tako_asks_about_files() {
    let writer = turn("", "Nothing to write.");
    let actors = [actor("writer", "tools: [read, edit]", &writer)];
    let test = LoopTest::prepare(FAKE_AGENT, SHIP, &actors);
    let test = after(&skipped("guess", 6), test, "");
    let off = ArmSetOffParams {
        name: "coach".to_string(),
        is_off: true,
        place: ArmOffPlace::You,
    };
    test.arms.app.set_arm_off(&off).unwrap();
    test.arms.start("writer", "/ship Give each request a key.");
    let guess = open_question(&test).guess.unwrap();
    assert_eq!(guess.question, WHICH_FILES);
    assert_eq!(guess.answer_with, AnswerWith::Files);
}

#[test]
fn a_skip_counts_as_the_hypothesis_and_not_the_guess_about_files() {
    let test = ships(&skipped("hypothesis", 9), "queue.ts", &nothing_to_ask());
    let guess = open_question(&test).guess.unwrap();
    assert_eq!(guess.question, WHICH_FILES);
    assert_eq!(guess.answer_with, AnswerWith::Files);
}

#[test]
fn the_right_reason_stays_in_takod_until_you_pick() {
    let coach = nothing_to_ask() + &turn(&gives_reasons(), "I asked.");
    let test = ships(&skipped("explain_back", 6), LOGIN, &coach);
    let explain = until_explain(&test, has_reasons);
    assert_eq!(explain.question, WHY);
    assert_eq!(explain.reasons.len(), 3);
    assert_eq!(explain.state, ExplainState::Ready);
    test.until_run_has("part: rests");
    assert!(test.run_file().contains("is_right: true"));
    let got = everything_the_app_got(&test);
    assert!(got.contains(RIGHT), "{got}");
    for secret in [WHY_RIGHT, WHY_WRONG, THOUGHT, "is_right"] {
        assert!(!got.contains(secret), "{secret}: {got}");
    }

    let test = test.restart_takod("coach", "");
    reply(&test, ExplainReply::Ask);
    let open = until_explain(&test, |explain| explain.state == ExplainState::Open);
    assert_eq!(open.reasons, explain.reasons);
    pick(&test, &open, WRONG);
    let gap = until_explain(&test, |explain| explain.state != ExplainState::Open);
    let ExplainState::OneGap {
        text,
        gap,
        at,
        can_try_again,
    } = gap.state
    else {
        panic!("not a gap: {:?}", gap.state);
    };
    assert_eq!((text.as_str(), gap.as_str()), (WRONG, WHY_WRONG));
    assert_eq!((at.unwrap().line, can_try_again), (2, false));
    reply(&test, ExplainReply::Skip);
    let owed = test.task().explain.unwrap();
    let text = Some(WRONG.to_string());
    assert_eq!(owed.state, ExplainState::Owed { text });
    let events = test.learner_events();
    assert!(events.contains("\"outcome\":\"wrong\""), "{events}");
    assert!(events.contains("-explain"), "{events}");
    let has_its_own_answer = "\"how\":\"skipped\",\"files\"";
    assert!(events.contains(has_its_own_answer), "{events}");
}

#[test]
fn a_new_task_keeps_the_reasons_you_didnt_pick_from() {
    let coach = nothing_to_ask() + &turn(&gives_reasons(), "I asked.");
    let test = ships(&skipped("explain_back", 6), LOGIN, &coach);
    let explain = until_explain(&test, has_reasons);
    let first = test.task().task;
    test.set_turns("writer", &turn("", "Nothing to write."));
    test.arms.start("writer", "/ship Rename a file.");
    let task = test.until_task(|task| task.task != first && task.explain.is_some());
    let still_there = task.explain.unwrap();
    assert_eq!(still_there.reasons, explain.reasons);

    reply(&test, ExplainReply::Ask);
    pick(&test, &still_there, RIGHT);
    let right = until_explain(&test, ExplainBack::is_over);
    let ExplainState::Right { why, .. } = right.state else {
        panic!("not right: {:?}", right.state);
    };
    assert_eq!(why, WHY_RIGHT);
}

#[test]
fn the_reasons_stay_when_the_time_for_the_coach_is_over() {
    let times = CoachTimes {
        for_a_question: Duration::from_secs(2),
        ..CoachTimes::default()
    };
    let coach = nothing_to_ask() + &turn(&gives_reasons(), "I asked.");
    let test = ships_with(times, &skipped("explain_back", 6), LOGIN, &coach);
    let explain = until_explain(&test, has_reasons);
    assert_eq!(explain.reasons.len(), 3);
    std::thread::sleep(times.for_a_question + Duration::from_secs(1));
    assert_eq!(test.task().explain.unwrap(), explain);
}

#[test]
fn a_new_task_gives_you_no_second_pick() {
    let coach = nothing_to_ask() + &turn(&gives_reasons(), "I asked.");
    let test = ships(&skipped("explain_back", 6), LOGIN, &coach);
    let explain = until_explain(&test, has_reasons);
    reply(&test, ExplainReply::Ask);
    pick(&test, &explain, WRONG);
    let gap = test.task().explain.unwrap();
    assert!(matches!(gap.state, ExplainState::OneGap { .. }), "{gap:?}");
    let first = test.task().task;
    test.set_turns("writer", &turn("", "Nothing to write."));
    test.arms.start("writer", "/ship Rename a file.");
    let task = test.until_task(|task| task.task != first && task.explain.is_some());
    assert_eq!(task.explain.unwrap(), gap);

    let again = TaskExplainParams {
        session: test.arms.session.clone(),
        task: task.task,
        reply: ExplainReply::Pick { choice: 0 },
        seconds: 14,
    };
    assert!(test.arms.app.explain_back(&again).is_err());
    reply(&test, ExplainReply::Skip);
    let events = test.learner_events();
    assert!(events.contains("\"outcome\":\"wrong\""), "{events}");
}

#[test]
fn after_your_verdict_the_coach_gives_the_reasons_too() {
    let question = gives(&["In the login", "In the queue", "In both"]);
    let after_the_verdict = judges(json!([])) + &gives_reasons();
    let coach = turn(&question, "I asked.") + &turn(&after_the_verdict, "I compared.");
    let test = ships(&skipped("explain_back", 6), LOGIN, &coach);
    test.until_task(|task| is_done(task) && task.open_guess().is_some());
    test.until_task(|task| task.explain.is_some());
    answer(&test, GuessReply::DontKnow);
    let explain = until_explain(&test, has_reasons);
    reply(&test, ExplainReply::Ask);
    pick(&test, &explain, RIGHT);
    let right = until_explain(&test, ExplainBack::is_over);
    let ExplainState::Right { why, .. } = right.state else {
        panic!("not right: {:?}", right.state);
    };
    assert_eq!(why, WHY_RIGHT);
    let events = test.learner_events();
    assert!(
        events.contains("\"question\":\"explain_back\",\"ability\""),
        "{events}"
    );
    assert!(events.contains("\"outcome\":\"right\""), "{events}");
}

#[test]
fn a_coach_that_cant_give_three_reasons_leaves_you_one_sentence() {
    let one = json!({
        "text": WHY,
        "ability": "understanding",
        "reasons": [reason(RIGHT, true, WHY_RIGHT)],
    });
    let tries = format!(
        "    - call_tool: {{ name: question_ask, arguments: {one}, says: Give 3 reasons }}\n"
    );
    let coach = nothing_to_ask() + &turn(&tries, "I can't.");
    let test = ships(&skipped("explain_back", 6), LOGIN, &coach);
    until_explain(&test, |explain| explain.question == WHY_ITS_SAFE);
    test.until_run_has("why_is_a_pick: true");
    test.until_run_has("part: rests");
    let explain = test.task().explain.unwrap();
    assert!(explain.reasons.is_empty(), "{explain:?}");
}
