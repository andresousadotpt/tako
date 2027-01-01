use std::time::Duration;

use serde_json::{Value, json};
use tako_integration::arms::rpc_error;
use tako_integration::loops::{Actor, LoopTest, call, turn, verdict};
use tako_protocol::client::CallError;
use tako_protocol::learning_session::{
    Learn, Pretest, PretestReply, ShownAt, TaskPretestParams, Topic, YouSaid,
};
use tako_protocol::task::{Confidence, LoopRunState, LoopStopped, RunStageState, Task};
use tako_protocol::types::Empty;
use takod::CoachTimes;

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");
const STAGES: &str = "stages:\n    - stage: read\n      arms: [reader]\n    - stage: pretest\n    - gate: plan\n    - stage: write\n      arms: [writer]\n    - stage: explain\n    - stage: due\n    - stage: close\n    - stage: keep\n";
const TOPIC: &str = "How the retry sends a key";
const SECOND: &str = "Keys live for 24 hours.";
const LOOK_FOR: &str = "who makes the key, and when";
const PAGE: &str = "https://example.com/keys";
const OPENS_THE_PAGE: &str = "    - send: { sessionUpdate: tool_call, toolCallId: page-1, title: Fetch, kind: fetch, rawInput: { url: \"https://example.com/keys\" } }\n";
const HANGS: &str = "    - expect: session/prompt\n    - wait_for_cancel\n";

fn learning() -> String {
    format!("name: ship\nintent: learning\nlearning: full\n{STAGES}")
}

fn question(text: &str, answer: &str, source: &Value) -> Value {
    let mut question = json!({
        "text": text,
        "ability": "understanding",
        "choices": ["Saved twice", "Saved once, by its key", "The client drops it"],
        "right": 2,
        "answer": answer,
    });
    for (name, value) in source.as_object().unwrap() {
        question[name] = value.clone();
    }
    question
}

fn asks(source: &Value) -> String {
    let asked = json!({
        "concepts": ["idempotency"],
        "look_for": LOOK_FOR,
        "questions": [
            question("What happens to a second write?", "The server sees the same key.", source),
            question("How long does a key live?", SECOND, source),
        ],
    });
    turn(&call("pretest_ask", asked), "I asked.")
}

fn in_the_readme() -> Value {
    json!({ "path": "README.md", "line": 1 })
}

fn actors<'a>(reader: &'a str, writer: &'a str, coach: &'a str) -> [Actor<'a>; 3] {
    let actor = |name, fields, turns| Actor {
        name,
        fields,
        turns,
    };
    [
        actor("reader", "tools: [read, web]", reader),
        actor("writer", "tools: [read, edit]", writer),
        actor("coach", "tools: [read]", coach),
    ]
}

fn prepare(loop_file: &str, reader: &str, coach: &str) -> LoopTest {
    prepare_with(CoachTimes::default(), loop_file, reader, coach)
}

fn prepare_with(times: CoachTimes, loop_file: &str, reader: &str, coach: &str) -> LoopTest {
    let writer = turn("", "I wrote an example.");
    let actors = actors(reader, &writer, coach);
    LoopTest::prepare_with(times, FAKE_AGENT, loop_file, &actors)
}

fn finds_the_idea() -> String {
    turn("", "A retry sends the key again.")
}

fn learn(test: &LoopTest, files: &[&str]) {
    let topic = Topic {
        name: TOPIC.to_string(),
        repo: None,
        files: files.iter().map(ToString::to_string).collect(),
        concepts: Vec::new(),
    };
    let mut params = test.arms.params(None, "reader", "");
    params.learn = Some(Learn {
        topic,
        why: None,
        minutes: 50,
    });
    test.arms.app.start_arm(&params).unwrap();
}

fn pretest(task: &Task) -> Option<&Pretest> {
    task.pretest()
}

fn until_pretest(test: &LoopTest, is_so: impl Fn(&Pretest) -> bool) -> Task {
    test.until_task(|task| pretest(task).is_some_and(&is_so))
}

fn is_asked(pretest: &Pretest) -> bool {
    matches!(pretest, Pretest::Asks { .. })
}

fn is_in(task: &Task, state: &LoopRunState) -> bool {
    task.run.as_ref().is_some_and(|run| run.state == *state)
}

fn reply(test: &LoopTest, reply: PretestReply) -> Result<Empty, CallError> {
    test.arms.app.answer_pretest(&TaskPretestParams {
        session: test.arms.session.clone(),
        task: test.task().task,
        reply,
        seconds: 7,
    })
}

fn pick(question: usize, choice: usize) -> PretestReply {
    PretestReply::Pick {
        question,
        choice,
        confidence: Confidence::FairlySure,
    }
}

fn right_choice(task: &Task) -> usize {
    let Some(Pretest::Asks { choices, .. }) = pretest(task) else {
        panic!("no question is open: {task:?}");
    };
    let right = choices
        .iter()
        .position(|own| own == "Saved once, by its key");
    right.unwrap()
}

fn history_of(test: &LoopTest, agent: &str) -> String {
    let history = test.arms.app.arm_history(&test.arm_of(agent)).unwrap();
    json!(history.updates).to_string()
}

#[test]
fn you_guess_before_anyone_teaches_you() {
    let test = prepare(&learning(), &finds_the_idea(), &asks(&in_the_readme()));
    learn(&test, &[]);

    let asked = until_pretest(&test, is_asked);
    assert!(is_in(&asked, &LoopRunState::WaitsForYourPart));
    let learning = asked.learning.as_ref().unwrap();
    assert_eq!(
        (learning.topic.name.as_str(), learning.minutes),
        (TOPIC, 50)
    );
    assert_eq!(learning.topic.files, ["README.md"]);
    assert_eq!(learning.topic.concepts, ["idempotency"]);
    let stages = asked.run.as_ref().unwrap().stages.iter();
    let now: Vec<&str> = stages
        .filter(|stage| stage.state == RunStageState::Now)
        .map(|stage| stage.name.as_str())
        .collect();
    assert_eq!(now, ["Pretest"]);
    assert!(!json!(asked).to_string().contains(SECOND));
    assert!(!history_of(&test, "coach").contains(SECOND));
    assert!(asked.hides(&test.arm_of("reader")));
    let reader = &test.prompts("reader")[0];
    assert!(reader.contains("50 minutes"), "{reader}");
    assert!(reader.contains(TOPIC), "{reader}");
    assert!(test.prompts("coach")[0].contains(TOPIC));

    let right = right_choice(&asked);
    assert!(reply(&test, PretestReply::GoOn).is_err());
    assert!(reply(&test, pick(1, right)).is_err());
    reply(&test, pick(0, right)).unwrap();
    assert!(reply(&test, pick(0, right)).is_err());
    reply(&test, PretestReply::DontKnow { question: 1 }).unwrap();

    let after = until_pretest(&test, |own| matches!(own, Pretest::Shows { .. }));
    let Some(Pretest::Shows { answers, look_for }) = pretest(&after) else {
        unreachable!();
    };
    let you: Vec<YouSaid> = answers.iter().map(|own| own.you).collect();
    assert_eq!(you, [YouSaid::Right, YouSaid::DontKnow]);
    assert_eq!(
        (answers[1].answer.as_str(), look_for.as_str()),
        (SECOND, LOOK_FOR)
    );
    assert!(matches!(&answers[0].at, ShownAt::Code(line) if line.path == "README.md"));
    assert!(!after.hides(&test.arm_of("reader")));
    assert!(test.prompts("writer").is_empty());

    reply(&test, PretestReply::GoOn).unwrap();
    let waits = test.until_task(|task| is_in(task, &LoopRunState::WaitsForGo));
    assert_eq!(pretest(&waits), None);
    let events = test.learner_events();
    let of_the_pretest = events
        .lines()
        .filter(|line| line.contains("\"question\":\"pretest\""));
    let of_the_pretest: Vec<&str> = of_the_pretest.collect();
    assert_eq!(of_the_pretest.len(), 2, "{events}");
    assert!(of_the_pretest[0].contains("README.md"), "{events}");
    assert!(of_the_pretest[0].contains("idempotency"), "{events}");
    assert!(of_the_pretest[1].contains("\"kind\":\"gap\""), "{events}");
}

#[test]
fn with_no_coach_you_go_on_with_no_questions() {
    let times = CoachTimes {
        for_a_pretest: Duration::from_millis(300),
        ..CoachTimes::default()
    };
    for (times, coach) in [
        (CoachTimes::default(), turn("", "Nothing to ask.")),
        (times, HANGS.to_string()),
    ] {
        let test = prepare_with(times, &learning(), &finds_the_idea(), &coach);
        learn(&test, &[]);

        let task = until_pretest(&test, |own| *own == Pretest::NotReady);
        assert!(is_in(&task, &LoopRunState::WaitsForYourPart));
        reply(&test, PretestReply::GoOn).unwrap();
        test.until_task(|task| is_in(task, &LoopRunState::WaitsForGo));
        assert!(!test.learner_events().contains("pretest"));
    }
}

#[test]
fn a_skip_makes_no_learning_debt() {
    let test = prepare(&learning(), &finds_the_idea(), &asks(&in_the_readme()));
    learn(&test, &["README.md"]);
    until_pretest(&test, is_asked);

    reply(&test, PretestReply::Skip).unwrap();

    test.until_task(|task| is_in(task, &LoopRunState::WaitsForGo));
    let events = test.learner_events();
    assert!(events.contains("\"kind\":\"skipped\""), "{events}");
    assert!(!events.contains("\"debt\""), "{events}");
}

#[test]
fn with_no_source_the_loop_stops_and_you_name_another_topic() {
    let reader = verdict(false, "Nothing in the repo or on the web.") + &finds_the_idea();
    let test = prepare(&learning(), &reader, &asks(&in_the_readme()));
    learn(&test, &[]);

    let why = LoopStopped::NoSource;
    let stopped = LoopRunState::Stopped { why };
    let task = test.until_task(|task| is_in(task, &stopped));
    assert!(test.prompts("coach").is_empty());
    let session = test.arms.session.clone();
    let refused = test.arms.app.go_on(&session, &task.task, None);
    assert!(rpc_error(refused).message.contains("another one"));

    test.set_turns("reader", &finds_the_idea());
    learn(&test, &[]);
    until_pretest(&test, is_asked);
}

#[test]
fn a_question_waits_through_a_restart() {
    let test = prepare(&learning(), &finds_the_idea(), &asks(&in_the_readme()));
    learn(&test, &[]);
    let asked = until_pretest(&test, is_asked);
    reply(&test, pick(0, right_choice(&asked))).unwrap();

    let test = test.restart_takod("coach", "");

    let asked = until_pretest(&test, |own| {
        matches!(own, Pretest::Asks { question: 1, .. })
    });
    reply(&test, pick(1, right_choice(&asked))).unwrap();
    reply(&test, PretestReply::GoOn).unwrap();
    test.until_task(|task| is_in(task, &LoopRunState::WaitsForGo));
}

#[test]
fn a_prompt_is_a_topic_you_named() {
    let test = prepare(&learning(), &finds_the_idea(), &asks(&in_the_readme()));
    test.arms.start("reader", "/ship why README.md says api");

    let task = until_pretest(&test, is_asked);

    let learning = task.learning.unwrap();
    assert_eq!(learning.topic.name, "why README.md says api");
    assert_eq!(learning.topic.files, ["README.md"]);
    assert!(learning.topic.repo.is_some());
    assert_eq!(learning.minutes, 25);
}

#[test]
fn any_other_task_goes_past_the_stages_of_a_learning_session() {
    let loop_file = format!("name: ship\nintent: feature\n{STAGES}");
    let test = prepare(&loop_file, &finds_the_idea(), &asks(&in_the_readme()));
    test.arms.start("reader", "/ship Add retry.");

    let task = test.until_task(|task| is_in(task, &LoopRunState::WaitsForGo));

    assert_eq!(task.learning, None);
    let stages = task.run.unwrap().stages;
    assert!(
        stages.iter().all(|stage| stage.name != "Pretest"),
        "{stages:?}"
    );
}

#[test]
fn with_no_folder_the_answer_counts_for_the_concept() {
    let reader = turn(OPENS_THE_PAGE, "The page says how long a key lives.");
    let writer = turn("", "I wrote an example.");
    let coach = asks(&json!({ "url": PAGE }));
    let actors = actors(&reader, &writer, &coach);
    let test = LoopTest::prepare_with_no_folder(FAKE_AGENT, &learning(), &actors);
    learn(&test, &[]);
    let asked = until_pretest(&test, is_asked);

    reply(&test, pick(0, right_choice(&asked))).unwrap();
    reply(&test, PretestReply::DontKnow { question: 1 }).unwrap();

    let shown = until_pretest(&test, |own| matches!(own, Pretest::Shows { .. }));
    let Some(Pretest::Shows { answers, .. }) = pretest(&shown) else {
        unreachable!();
    };
    let url = PAGE.to_string();
    assert_eq!(answers[0].at, ShownAt::Page { url });
    let home = test.home.path().join("learner/events.jsonl");
    let events = std::fs::read_to_string(home).unwrap();
    assert!(events.contains("idempotency"), "{events}");
}
