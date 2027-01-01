use std::fs;

use serde_json::{Value, json};
use tako_integration::lessons::{
    LOOK_FOR, closes, explains, is_in, repo_of, until_done, until_the_close, until_the_idea,
    uses_time,
};
use tako_integration::loops::{Actor, LoopTest, call, turn};
use tako_integration::terminals::wait_until;
use tako_integration::traces::{
    EXPLORE, FIRST_CHANGE, GOAL, api, finds, guesses, learning_of, makes_the_map, says,
    sync_service, the_map, until_the_trace,
};
use tako_protocol::explain::ExplainReply;
use tako_protocol::learning_session::{PretestReply, TimeReply};
use tako_protocol::retro::RetroReply;
use tako_protocol::task::{LoopRunState, Task};
use tako_protocol::trace::{HowFound, TraceNow, TraceReply};

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");
const ABOUT_YOUR_GUESS: &str = "It compares a version, not a time.";
const IDEA: &str = "Why does a version decide, and not the time?";
const SECRETS: [&str; 6] = [
    "push()",
    "POST /sync",
    "merge()",
    "update notes",
    "How to look for it",
    "What is saved?",
];

fn actor<'a>(name: &'a str, fields: &'a str, turns: &'a str) -> Actor<'a> {
    Actor {
        name,
        fields,
        turns,
    }
}

fn nothing_to_ask() -> String {
    turn("", "Nothing to ask.")
}

fn prepare(reader: &str, coach: &str) -> LoopTest {
    let add = call(
        "step_add",
        json!({ "text": "Read the queue", "size": "small" }),
    );
    let splitter = turn(&add, "One session.");
    let actors = [
        actor("reader", "tools: [read]", reader),
        actor("coach", "tools: [read]", coach),
        actor("splitter", "tools: [read]\noutput: plan", &splitter),
    ];
    let repos = [sync_service(), api()];
    LoopTest::prepare_in_two_repos(repos, FAKE_AGENT, EXPLORE, &actors)
}

fn tracing(coach: &str) -> LoopTest {
    let test = prepare(&makes_the_map(), coach);
    test.arms.start("reader", GOAL);
    test
}

fn question(text: &str) -> Value {
    json!({
        "text": text,
        "ability": "understanding",
        "choices": ["The newest wins", "The higher version wins", "Both stay"],
        "right": 2,
        "answer": "The higher version wins.",
        "path": "sync/queue.ts",
        "line": 1,
    })
}

fn asks_first() -> String {
    let asked = json!({
        "concepts": ["versions"],
        "look_for": LOOK_FOR,
        "questions": [question("Two devices edit one note. Which stays?"), question("And offline?")],
        "about_the_guess": { "hop": 3, "text": ABOUT_YOUR_GUESS },
    });
    let mut gives_it_away = asked.clone();
    gives_it_away["look_for"] = json!("what merge() does");
    let refused = json!({
        "name": "pretest_ask",
        "arguments": gives_it_away,
        "says": "You give merge away, and the user still looks for it. Say it without that name.",
    });
    let refused = format!("    - call_tool: {refused}\n");
    turn(&(refused + &call("pretest_ask", asked)), "I asked.")
}

fn judges_and_asks() -> String {
    let verdict = json!({
        "guess": [{ "text": "the last write wins", "right": false }],
        "result": [{ "text": "The version decides", "surprise": true }],
        "why": "The clocks of two devices differ.",
    });
    let asked = json!({ "text": IDEA, "ability": "understanding" });
    turn(
        &(call("guess_judge", verdict) + &call("question_ask", asked)),
        "I compared them.",
    )
}

fn sent(task: &Task) -> String {
    json!(task).to_string()
}

fn events_of_the_trace(test: &LoopTest) -> Vec<Value> {
    let events = test.learner_events();
    let events = events
        .lines()
        .map(|line| serde_json::from_str(line).unwrap());
    events
        .filter(|event: &Value| event["question"] == "trace")
        .collect()
}

#[test]
fn you_follow_one_path_through_two_repos() {
    let test = tracing(&(asks_first() + &judges_and_asks()));
    guesses(&test, "the last write wins");

    let first = until_the_trace(&test);
    let task = test.task();
    let learning = learning_of(&task);
    assert_eq!(learning.minutes, 25);
    assert!(learning.topic.name.contains("two devices edit a note"));
    assert_eq!((first.files.len(), first.hops.len()), (6, 0));
    assert_eq!(first.imports, [(0, 1)]);
    for secret in SECRETS {
        assert!(!sent(&task).contains(secret), "{secret}");
    }
    assert!(task.hides(&test.arm_of("reader")));
    let coach = &test.prompts("coach")[0];
    assert!(
        coach.contains("3. `merge()` in `services/merge.ts:1`"),
        "{coach}"
    );
    assert!(coach.contains("the last write wins"), "{coach}");

    let second = finds(&test, 0, 0);
    assert_eq!(second.hops[0].how, HowFound::AtOnce);
    assert!(matches!(&second.now, TraceNow::Asks { question, .. } if question == "Who gets it?"));
    let typed = |text: &str| TraceReply::Words {
        text: text.to_string(),
    };
    let asked = says(&test, 1, typed("What is a route?")).unwrap();
    assert!(!asked.is_an_answer);
    assert!(
        says(&test, 1, typed("routes/sync.ts"))
            .unwrap()
            .is_an_answer
    );

    let missed = finds(&test, 2, 1);
    assert!(matches!(
        missed.now,
        TraceNow::Asks {
            not_in: Some(1),
            ..
        }
    ));
    assert_eq!(missed.about_your_guess, None);
    let third = finds(&test, 2, 4);
    assert_eq!(third.hops[2].how, HowFound::OnTheSecondTry);
    assert_eq!(third.about_your_guess.as_deref(), Some(ABOUT_YOUR_GUESS));
    assert!(says(&test, 3, TraceReply::GoOn).is_err());
    says(&test, 3, TraceReply::ShowMe).unwrap();

    let task = test.task();
    let ended = task.trace().unwrap();
    assert_eq!((&ended.now, ended.found()), (&TraceNow::Ended, 3));
    assert_eq!(ended.first_change.as_deref(), Some(FIRST_CHANGE));
    assert_eq!(learning_of(&task).topic.files, ["sync/client.ts"]);
    assert!(!task.hides(&test.arm_of("reader")));
    assert!(task.compares.is_empty());
    let events = events_of_the_trace(&test);
    let of_the_file = |path: &str| {
        let mut events = events.iter();
        let found = events.find(|event| event["files"] == json!([path]));
        let event = found.expect("the hop isn't saved");
        (event["kind"].clone(), event["outcome"].clone())
    };
    assert_eq!(events.len(), 4);
    for (path, kind, outcome) in [
        ("sync/client.ts", "answered", json!("right")),
        ("routes/sync.ts", "answered", json!("right")),
        ("services/merge.ts", "answered", json!("close")),
        ("db/notes.sql", "gap", Value::Null),
    ] {
        assert_eq!(of_the_file(path), (json!(kind), outcome), "{path}");
    }

    says(&test, 4, TraceReply::GoOn).unwrap();
    let explain = until_the_idea(&test);
    assert_eq!(explain.question, IDEA);
    assert_eq!(test.task().compares.len(), 1);
    assert_eq!(test.prompts("coach").len(), 2);
    explains(&test, ExplainReply::Skip).unwrap();
    until_the_close(&test);
    assert!(test.prompts("splitter").is_empty());
    let text = "Who makes the version?".to_string();
    closes(&test, RetroReply::Save { text }).unwrap();

    let done = until_done(&test);
    assert!(learning_of(&done).ended.is_some());
    assert_eq!(done.trace().unwrap().now, TraceNow::Over);
    assert_eq!(done.plan.unwrap().steps[0].text, "Read the queue");
    let splitter = &test.prompts("splitter")[0];
    for told in [
        "`merge()` in `services/merge.ts:1`: found on the second try",
        "`update notes` in `db/notes.sql:1`: not found",
        "Who makes the version?",
        FIRST_CHANGE,
    ] {
        assert!(splitter.contains(told), "{told}: {splitter}");
    }
    assert_eq!(test.prompts("reader").len(), 1);
}

#[test]
fn with_the_dial_on_ship_you_get_the_map_in_words_and_the_plan() {
    let reader = turn("", "The map in words.");
    let test = prepare(&reader, &nothing_to_ask());
    repo_of(&test);
    for repo in test.arms.app.list_repos().unwrap().repos {
        let folder = test.home.path().join("repos").join(&repo.repo.0);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("settings.yaml"), "learning_dial: ship\n").unwrap();
    }
    test.arms.start("reader", GOAL);

    let done = until_done(&test);

    assert_eq!(done.learning, None);
    assert_eq!(done.plan.unwrap().steps.len(), 1);
    let reader = &test.prompts("reader")[0];
    assert!(!reader.contains("map_set"), "{reader}");
    assert!(test.prompts("coach").is_empty());
}

#[test]
fn with_no_map_you_go_on() {
    let test = prepare(&turn("", "There is one file."), &nothing_to_ask());
    test.arms.start("reader", GOAL);
    guesses(&test, "the last write wins");
    test.until_task(|task| task.pretest().is_some_and(|own| !own.is_coming()));
    tako_integration::lessons::reply(&test, PretestReply::GoOn).unwrap();

    let task = test.until_task(|task| {
        let learning = task.learning.as_ref();
        learning.is_some_and(|own| own.has_no_path)
    });
    assert!(!task.hides(&test.arm_of("reader")));
    assert!(says(&test, 0, TraceReply::ShowMe).is_err());
    says(&test, 0, TraceReply::GoOn).unwrap();

    until_the_idea(&test);
    assert!(events_of_the_trace(&test).is_empty());
}

#[test]
fn the_reader_hears_why_its_map_is_refused() {
    let refused = |change: &dyn Fn(&mut Value), why: &str| {
        let mut map = the_map();
        change(&mut map);
        let call = json!({ "name": "map_set", "arguments": map, "says": why });
        format!("    - call_tool: {call}\n")
    };
    let calls = [
        refused(
            &|map| map["files"][0]["path"] = json!("../secret.txt"),
            "../secret.txt isn't a file that the user may see.",
        ),
        refused(
            &|map| map["files"][2]["path"] = json!("gone.ts"),
            "gone.ts isn't a file that the user may see.",
        ),
        refused(
            &|map| map["hops"][0]["line"] = json!(1),
            "Line 1 of sync/client.ts doesn't hold push(). Give the line that does.",
        ),
        refused(
            &|map| map["hops"][0]["hint"] = json!("Look for push."),
            "The hint of hop 1 gives push away. Say it without that name.",
        ),
        refused(
            &|map| {
                map["files"].as_array_mut().unwrap().remove(0);
            },
            "sync/client.ts is in a hop, so put it in files too.",
        ),
        call("map_set", the_map()),
    ];
    let reader = turn(&calls.concat(), "A write goes through two repos.");
    let test = prepare(&reader, &nothing_to_ask());
    test.arms.start("reader", GOAL);
    guesses(&test, "the last write wins");

    let trace = until_the_trace(&test);

    assert_eq!(trace.files.len(), 6);
}

#[test]
fn an_open_hop_waits_through_a_restart() {
    let test = tracing(&nothing_to_ask());
    guesses(&test, "the last write wins");
    until_the_trace(&test);
    finds(&test, 0, 0);
    finds(&test, 1, 0);
    says(&test, 1, TraceReply::Hint).unwrap();

    let test = test.restart_takod("coach", "");

    let task = test.until_task(|task| is_in(task, &LoopRunState::WaitsForYourPart));
    let TraceNow::Asks { hint, not_in, .. } = &task.trace().unwrap().now else {
        panic!("the hop is closed");
    };
    assert_eq!((hint.is_some(), *not_in), (true, Some(0)));
    assert!(!sent(&task).contains("POST /sync"));
    assert_eq!(finds(&test, 1, 3).hops[1].how, HowFound::WithAHint);
}

#[test]
fn when_the_time_is_up_you_finish_the_open_hop_and_explain() {
    let test = tracing(&nothing_to_ask());
    guesses(&test, "the last write wins");
    until_the_trace(&test);
    finds(&test, 0, 0);
    uses_time(&test, TimeReply::Used { seconds: 1600 });
    assert!(test.task().trace().unwrap().asks());

    let trace = finds(&test, 1, 3);

    assert_eq!((trace.now.clone(), trace.found()), (TraceNow::Ended, 2));
    assert_eq!(trace.hops.len(), 4);
    assert_eq!(events_of_the_trace(&test).len(), 2);
    says(&test, 4, TraceReply::GoOn).unwrap();
    until_the_idea(&test);
}

#[test]
fn a_skip_shows_the_rest_and_makes_no_learning_debt() {
    let test = tracing(&nothing_to_ask());
    guesses(&test, "the last write wins");
    until_the_trace(&test);

    says(&test, 0, TraceReply::Skip).unwrap();

    let task = test.task();
    let trace = task.trace().unwrap();
    assert_eq!((trace.hops.len(), trace.found()), (4, 0));
    wait_until("the skip is saved", || {
        events_of_the_trace(&test).len() == 1
    });
    let events = events_of_the_trace(&test);
    assert_eq!(events[0]["kind"], "skipped");
    assert_eq!(events[0]["debt"], Value::Null);
}
