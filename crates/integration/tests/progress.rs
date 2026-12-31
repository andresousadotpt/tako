use std::fs::{self, Permissions};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use jiff::Timestamp;
use serde_json::{Value, json};
use tako_integration::TestTakod;
use tako_integration::arms::rpc_error;
use tako_protocol::progress::MostAnswers;
use tako_protocol::types::ClientKind;
use tako_testkit::TempHome;

fn write(home: &Path, file: &str, lines: &[Value]) {
    let path = home.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let text: String = lines.iter().map(|line| format!("{line}\n")).collect();
    fs::write(path, text).unwrap();
}

#[test]
fn the_month_counts_every_log_and_needs_no_session() {
    let home = TempHome::new();
    let now = Timestamp::now().to_string();
    let answered = |question: &str, more: Value| {
        let mut line = json!({
            "at": now,
            "kind": "answered",
            "question": question,
            "ability": "reading",
            "outcome": "right",
            "seconds": 20,
            "concepts": ["Retries"],
        });
        let fields = more.as_object().unwrap().clone();
        line.as_object_mut().unwrap().extend(fields);
        line
    };
    let guess = |task: u32| {
        let task = json!({ "session": "api", "task": format!("task-{task}") });
        answered("guess", task)
    };
    let guesses: Vec<Value> = (1..=5).map(guess).collect();
    write(
        home.path(),
        "repos/github.com/acme/api/events.jsonl",
        &guesses,
    );
    write(
        home.path(),
        "repos/github.com/acme/web/events.jsonl",
        &guesses[..1],
    );
    let practiced = answered("practice", json!({}));
    write(home.path(), "learner/events.jsonl", &[practiced]);
    let url = "https://github.com/acme/api/pull/12";
    let merged = json!({ "at": now, "url": url });
    write(
        home.path(),
        "repos/github.com/acme/api/merged.jsonl",
        &[merged],
    );
    let review =
        json!({ "at": now, "item": "why", "rating": "good", "seconds": 20, "arms_worked": true });
    write(home.path(), "practice/reviews.jsonl", &[review]);

    let takod = TestTakod::start_in(home, |_| ());
    let month = takod.connect_as(ClientKind::App).progress_month().unwrap();
    let shipped = (month.shipped.pull_requests, month.shipped.repos);
    assert_eq!(shipped, (1, 1));
    let guesses = month.predictions.this_month;
    assert_eq!((guesses.answers, guesses.percent), (5, Some(100)));
    assert_eq!((month.concepts.proven, month.concepts.new), (1, 1));
    assert_eq!(month.practice.items, 1);
    assert_eq!(month.practice.most, Some(MostAnswers::WhileArmsWorked));
    let took = month.learning_took;
    assert_eq!((took.seconds_in_tasks, took.seconds_in_practice), (100, 20));
    let tentacles: Vec<_> = month.pet.tentacles.iter().map(|own| &own.concept).collect();
    assert_eq!(tentacles, ["Retries"]);
}

#[test]
fn a_file_that_cant_be_read_says_why() {
    let home = TempHome::new();
    let file = "repos/github.com/acme/api/merged.jsonl";
    write(home.path(), file, &[]);
    let path = home.path().join(file);
    fs::set_permissions(&path, Permissions::from_mode(0o000)).unwrap();
    let takod = TestTakod::start_in(home, |_| ());
    let error = rpc_error(takod.connect_as(ClientKind::App).progress_month());
    assert!(error.message.starts_with("can't read "), "{error:?}");
    assert!(
        error.message.ends_with("merged.jsonl: Permission denied"),
        "{error:?}"
    );
}
