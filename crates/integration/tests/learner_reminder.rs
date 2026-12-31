use std::fs;

use serde_json::json;
use tako_integration::loops::{Actor, LoopTest, turn};
use tako_integration::terminals::wait_until;
use tako_protocol::learner::DebtReminder;
use tako_protocol::task::{LoopRunState, Task};

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");
const LOOP: &str = "name: ship\nstages:\n    - stage: write\n      arms: [writer]\n";
const HANGS: &str = "    - expect: session/prompt\n    - wait_for_cancel\n";

struct Skip<'a> {
    debt: &'a str,
    files: &'a [&'a str],
    of_this_session: bool,
}

fn prepared(loop_file: &str, turns: &str) -> LoopTest {
    let writer = Actor {
        name: "writer",
        fields: "tools: [read, edit]",
        turns,
    };
    LoopTest::prepare(FAKE_AGENT, loop_file, &[writer])
}

fn start(test: &LoopTest) {
    test.arms.start("writer", "/ship Give each request a key.");
}

fn is_done(task: &Task) -> bool {
    let run = task.run.as_ref();
    run.is_some_and(|run| run.state == LoopRunState::Done)
}

fn done_with(loop_file: &str) -> LoopTest {
    let test = prepared(loop_file, &turn("", "A request has a key."));
    start(&test);
    test.until_task(is_done);
    test
}

fn earlier<'a>(debt: &'a str, files: &'a [&'a str]) -> Skip<'a> {
    Skip {
        debt,
        files,
        of_this_session: false,
    }
}

fn made_at(test: &LoopTest) -> String {
    let sessions = test.home.path().join("sessions");
    let file = sessions.join(format!("{}.yaml", test.arms.session.0));
    let saved = fs::read_to_string(file).unwrap();
    let mut lines = saved.lines();
    let made_at = lines.find_map(|line| line.strip_prefix("session_made_at: "));
    made_at.unwrap().trim_matches(['"', '\'']).to_string()
}

fn owe(test: &LoopTest, skips: &[Skip]) {
    wait_until("the repo has an ID", || {
        !test.arms.app.list_repos().unwrap().repos.is_empty()
    });
    let repo = test.arms.app.list_repos().unwrap().repos.remove(0).repo;
    let folder = test.home.path().join("repos").join(repo.0);
    fs::create_dir_all(&folder).unwrap();
    let line = |(day, skip): (usize, &Skip)| {
        let (session, made_at) = if skip.of_this_session {
            (test.arms.session.0.as_str(), made_at(test))
        } else {
            ("earlier", "2026-12-01T10:00:00Z".to_string())
        };
        let line = json!({
            "at": format!("2026-12-{:02}T10:00:00Z", day + 1), "kind": "skipped",
            "question": "guess", "debt": skip.debt, "how": "peeked", "files": skip.files,
            "session": session, "session_made_at": made_at,
        });
        format!("{line}\n")
    };
    let log: String = skips.iter().enumerate().map(line).collect();
    fs::write(folder.join("events.jsonl"), log).unwrap();
    wait_until("takod reads the skips", || {
        test.arms.app.learner_debt().unwrap().skipped.len() == skips.len()
    });
}

fn reminder(test: &LoopTest) -> Option<DebtReminder> {
    let session = &test.arms.session;
    test.arms.app.learner_reminder(session).unwrap().reminder
}

#[test]
fn it_counts_what_you_skipped_in_other_sessions_and_gives_the_oldest_with_a_file() {
    let test = done_with(LOOP);
    assert_eq!(reminder(&test), None);
    let its_own = Skip {
        of_this_session: true,
        ..earlier("its-own", &["key.ts"])
    };
    let skips = [
        its_own,
        earlier("no-file", &[]),
        earlier("oldest", &["net.ts"]),
        earlier("newest", &["queue.ts"]),
    ];
    owe(&test, &skips);
    let reminder = reminder(&test).unwrap();
    assert_eq!(reminder.items, 3);
    assert_eq!(reminder.oldest.debt, "oldest");
    assert_eq!(reminder.oldest.files, ["net.ts"]);
}

#[test]
fn with_no_file_to_open_theres_no_reminder() {
    let test = done_with(LOOP);
    owe(&test, &[earlier("no-file", &[])]);
    assert_eq!(reminder(&test), None);
}

#[test]
fn after_you_saw_it_it_never_comes_back_also_after_a_restart() {
    let test = done_with(LOOP);
    owe(&test, &[earlier("oldest", &["net.ts"])]);
    assert!(reminder(&test).is_some());
    assert!(reminder(&test).is_some());
    let session = test.arms.session.clone();
    test.arms.app.learner_reminded(&session).unwrap();
    assert_eq!(reminder(&test), None);

    let test = test.restart_takod("writer", "");
    let again = test.arms.app.learner_reminder(&session).unwrap();
    assert_eq!(again.reminder, None);
    let still_owed = test.arms.app.learner_debt().unwrap().skipped;
    assert_eq!(still_owed.len(), 1);
}

#[test]
fn it_waits_until_the_loop_is_done() {
    let test = prepared(LOOP, HANGS);
    start(&test);
    test.until_prompted("writer");
    owe(&test, &[earlier("oldest", &["net.ts"])]);
    assert_eq!(reminder(&test), None);
}

#[test]
fn a_loop_or_a_dial_with_learning_off_never_reminds_you() {
    let quiet = done_with(&format!("{LOOP}learning: none\n"));
    owe(&quiet, &[earlier("oldest", &["net.ts"])]);
    assert_eq!(reminder(&quiet), None);

    let ships = prepared(LOOP, &turn("", "A request has a key."));
    let settings = ships.home.path().join("settings.yaml");
    fs::write(settings, "learning_dial: ship\n").unwrap();
    wait_until("takod reads the dial", || {
        let settings = ships.arms.app.get_settings().unwrap();
        settings.values.get("learning_dial") == Some(&json!("ship"))
    });
    start(&ships);
    ships.until_task(is_done);
    owe(&ships, &[earlier("oldest", &["net.ts"])]);
    assert_eq!(reminder(&ships), None);
}
