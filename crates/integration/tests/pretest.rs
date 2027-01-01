use std::time::Duration;

use serde_json::json;
use tako_integration::arms::rpc_error;
use tako_integration::git::repo_with_readme;
use tako_integration::lessons::{
    LOOK_FOR, SECOND, STAGES, TOPIC, about, actors, asks, finds_the_idea, in_the_readme, is_asked,
    is_in, learn, learn_about, learning, pick, reply, right_choice, until_pretest,
};
use tako_integration::loops::{LoopTest, turn, verdict};
use tako_protocol::learning_session::{Pretest, PretestReply, ShownAt, YouSaid};
use tako_protocol::task::{LoopRunState, LoopStopped, RunStageState};
use takod::{CoachTimes, Config};

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");
const PAGE: &str = "https://example.com/keys";
const OPENS_THE_PAGE: &str = "    - send: { sessionUpdate: tool_call, toolCallId: page-1, title: Fetch, kind: fetch, rawInput: { url: \"https://example.com/keys\" } }\n";
const HANGS: &str = "    - expect: session/prompt\n    - wait_for_cancel\n";

fn prepare(loop_file: &str, reader: &str, coach: &str) -> LoopTest {
    prepare_with(CoachTimes::default(), loop_file, reader, coach)
}

fn prepare_with(times: CoachTimes, loop_file: &str, reader: &str, coach: &str) -> LoopTest {
    let writer = turn("", "I wrote an example.");
    let actors = actors(reader, &writer, coach);
    LoopTest::prepare_with(times, FAKE_AGENT, loop_file, &actors)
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
    let Some(Pretest::Shows { answers, look_for }) = after.pretest() else {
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
    assert_eq!(waits.pretest(), None);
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
fn auto_teaches_you_with_the_learning_loop_that_tako_ships() {
    let of_another_intent = format!("name: ship\nintent: feature\n{STAGES}");
    let (reader, coach) = (finds_the_idea(), asks(&in_the_readme()));
    let writer = turn("", "I wrote an example.");
    let actors = actors(&reader, &writer, &coach);
    let test = LoopTest::prepare_changed(
        repo_with_readme("# api\n"),
        CoachTimes::default(),
        |config| config.auto_picks_from = Config::new(config.home.clone()).auto_picks_from,
        FAKE_AGENT,
        &of_another_intent,
        &actors,
    );
    test.arms
        .start("reader", "Teach me why README.md says api.");

    let task = until_pretest(&test, is_asked);

    assert_eq!(task.plan.unwrap().loop_choice.runs, "learning");
    assert!(task.learning.is_some());
    let stages = task.run.unwrap().stages;
    let arms: Vec<&str> = stages
        .iter()
        .flat_map(|stage| &stage.arms)
        .map(|arm| arm.name.as_str())
        .collect();
    assert_eq!(arms, ["Researcher"]);
}

#[test]
fn a_topic_you_only_name_gets_the_files_in_its_name() {
    let test = prepare(&learning(), &finds_the_idea(), &asks(&in_the_readme()));
    learn_about(&test, "why README.md says api", &[]);

    let task = test.until_task(|task| task.learning.is_some());

    let learning = task.learning.unwrap();
    assert_eq!(learning.topic.files, ["README.md"]);
    assert!(learning.topic.repo.is_some());
    assert_eq!(learning.minutes, 50);
}

#[test]
fn another_topic_replaces_a_session_that_waits_for_go() {
    let test = prepare(&learning(), &finds_the_idea(), &asks(&in_the_readme()));
    learn(&test, &["README.md"]);
    let first = until_pretest(&test, is_asked);
    let refused = test.arms.app.start_arm(&about(&test, "keys", &[]));
    assert!(rpc_error(refused).message.contains("A loop already runs"));

    reply(&test, PretestReply::Skip).unwrap();
    test.until_task(|task| is_in(task, &LoopRunState::WaitsForGo));
    test.set_turns("reader", &finds_the_idea());
    learn_about(&test, "keys", &[]);

    let second = test.until_task(|task| {
        let topic = task.learning.as_ref().map(|own| own.topic.name.as_str());
        topic == Some("keys")
    });
    assert_ne!(first.task, second.task);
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
    let Some(Pretest::Shows { answers, .. }) = shown.pretest() else {
        unreachable!();
    };
    let url = PAGE.to_string();
    assert_eq!(answers[0].at, ShownAt::Page { url });
    let home = test.home.path().join("learner/events.jsonl");
    let events = std::fs::read_to_string(home).unwrap();
    assert!(events.contains("idempotency"), "{events}");
}
