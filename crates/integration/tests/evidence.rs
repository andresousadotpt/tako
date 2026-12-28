use serde_json::{Value, json};
use tako_integration::loops::{Actor, HOME, LoopTest, call, turn, two_steps};
use tako_protocol::evidence::EvidenceVerdict;
use tako_protocol::guess::{AnswerWith, GuessAnswer, GuessReply, TaskAnswerParams};
use tako_protocol::task::{Compare, CompareOutcome, Confidence, Task};

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");
const DEBUG: &str = "name: ship\nintent: debug\nstages:\n    - stage: predict\n      question: What do you think the cause is?\n    - stage: plan\n      arms: [splitter]\n    - stage: try\n      arms: [tester]\n      per: step\n    - stage: compare\n    - stage: keep\n";
const EXPLORE: &str = "name: ship\nintent: explore\nstages:\n    - stage: predict\n      question: Where does a request come in?\n    - stage: read\n      arms: [reader]\n    - stage: compare\n    - stage: keep\n";
const YOUR_IDEA: &str = "The key has\nthe locale in it";
const FOUND: &str = "The client sends the time zone with seconds.";

fn actor<'a>(name: &'a str, fields: &'a str, turns: &'a str) -> Actor<'a> {
    Actor {
        name,
        fields,
        turns,
    }
}

fn after_your_guess() -> String {
    format!("    - wait_for_file: \"{HOME}/asked\"\n")
}

fn finds(verdict: &str) -> String {
    let evidence = json!({
        "verdict": verdict,
        "text": FOUND,
        "code": "const key = path + tz",
        "source": "README.md:1, ../secret.txt:4",
    });
    turn(&call("evidence_add", evidence), "I tested one idea.")
}

fn judges(guess: Value) -> String {
    let verdict = json!({
        "guess": guess,
        "result": [{ "text": "The time zone is in it", "surprise": true }],
        "why": "A key that never repeats turns the cache off.",
    });
    turn(&call("guess_judge", verdict), "I compared them.")
}

fn debugs(tester: &str, coach: &str) -> LoopTest {
    let prompt = "session/prompt\n";
    let waits = format!("{prompt}{}", after_your_guess());
    let splits = two_steps().replacen(prompt, &waits, 1);
    let actors = [
        actor("splitter", "tools: [read]\noutput: plan", &splits),
        actor("tester", "tools: [read]", tester),
        actor("coach", "tools: [read]", coach),
    ];
    let test = LoopTest::prepare(FAKE_AGENT, DEBUG, &actors);
    test.arms.start("splitter", "/ship The cache never hits.");
    test
}

fn guess(test: &LoopTest, text: &str) -> Task {
    let task = test.until_task(|task| task.open_guess().is_some());
    let reply = GuessReply::Guess {
        answer: GuessAnswer::Words {
            text: text.to_string(),
        },
        confidence: Confidence::FairlySure,
    };
    let params = TaskAnswerParams {
        session: test.arms.session.clone(),
        task: task.task.clone(),
        reply,
        seconds: 9,
    };
    test.arms.app.answer_guess(&params).unwrap();
    std::fs::write(test.home.path().join("asked"), "").unwrap();
    task
}

fn compared(test: &LoopTest) -> (Task, Compare) {
    let task = test.until_task(|task| !task.compares.is_empty());
    let compare = task.compares[0].clone();
    (task, compare)
}

#[test]
fn an_arm_tests_your_idea_and_the_cause_is_the_result() {
    let coach = judges(json!([{ "text": "The locale is in it", "right": false }]));
    let test = debugs(&finds("cause"), &coach);
    let asked = guess(&test, YOUR_IDEA).guess.unwrap();
    assert_eq!(asked.question, "What do you think the cause is?");
    assert_eq!(asked.answer_with, AnswerWith::Words);
    assert_eq!(asked.found_by.as_deref(), Some("tester"));

    let (task, compare) = compared(&test);
    assert!(task.run.unwrap().shows_evidence);
    let steps = task.plan.unwrap().steps;
    assert_eq!(steps[0].text, "The key has the locale in it");
    assert_eq!(steps.len(), 3);
    assert_eq!(task.evidence.len(), 3);
    let ideas = task.evidence.iter().map(|one| one.idea.clone().unwrap());
    let yours: Vec<_> = ideas.filter(|idea| idea.yours).collect();
    assert_eq!(yours.len(), 1);
    assert_eq!((yours[0].number, &yours[0].text), (1, &steps[0].text));
    assert_eq!(task.evidence[0].verdict, EvidenceVerdict::Cause);
    assert_eq!(task.evidence[0].by.name, "tester");

    assert_eq!(compare.outcome(), CompareOutcome::Surprise);
    assert_eq!(compare.by.name, "tester");
    assert!(compare.was_found);
    let told = &test.prompts("coach")[0];
    assert!(told.contains(FOUND), "{told}");
    assert!(told.contains("The user was fairly sure."), "{told}");
    let events = test.until_answered();
    assert!(events.contains("debugging"), "{events}");
    assert!(events.contains("README.md"), "{events}");
    assert!(!events.contains("secret.txt"), "{events}");
}

#[test]
fn with_no_cause_your_guess_counts_for_nothing_and_no_coach_starts() {
    let test = debugs(&finds("supports"), &judges(json!([])));
    guess(&test, YOUR_IDEA);
    let (_, compare) = compared(&test);
    assert_eq!(compare.outcome(), CompareOutcome::NotChecked);
    assert_eq!(compare.result[0].text, "No idea is proven yet.");
    assert_eq!(test.prompts("coach"), Vec::<String>::new());
    assert!(!test.learner_events().contains("answered"));
}

#[test]
fn a_loop_that_only_reads_checks_your_guess_too() {
    let reads = turn(&after_your_guess(), "Requests come in at src/server.ts.");
    let coach = judges(json!([{ "text": "In the router", "right": false }]));
    let actors = [
        actor("reader", "tools: [read]", &reads),
        actor("coach", "tools: [read]", &coach),
    ];
    let test = LoopTest::prepare(FAKE_AGENT, EXPLORE, &actors);
    test.arms.start("reader", "/ship How does it work?");
    guess(&test, "In the router");
    let (task, compare) = compared(&test);
    assert_eq!(task.evidence, []);
    assert_eq!(compare.by.name, "reader");
    assert!(compare.was_found);
    let told = &test.prompts("coach")[0];
    assert!(
        told.contains("Requests come in at src/server.ts."),
        "{told}"
    );
    assert!(test.until_answered().contains("reading"));
}

#[test]
fn a_loop_with_no_compare_shows_evidence_too() {
    let reads = turn(&after_your_guess(), "Two ideas.");
    let tester = finds("cause");
    let actors = [
        actor("splitter", "tools: [read]", &reads),
        actor("tester", "tools: [read]", &tester),
    ];
    let own = DEBUG.replace("    - stage: compare\n", "");
    let test = LoopTest::prepare(FAKE_AGENT, &own, &actors);
    test.arms.start("splitter", "/ship The cache never hits.");
    guess(&test, YOUR_IDEA);
    let task = test.until_task(|task| !task.evidence.is_empty());
    assert!(task.run.unwrap().shows_evidence);
}
