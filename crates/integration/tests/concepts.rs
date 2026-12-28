use std::fs;
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tako_integration::WAIT;
use tako_integration::loops::{Actor, LoopTest, call, turn};
use tako_protocol::task::{LoopRunState, LoopStopped, Task};

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");
const SHIP: &str = "name: ship\nintent: feature\nstages:\n    - stage: read\n      arms: [reader]\n    - stage: remember\n      arms: [scribe]\n";
const POLL: Duration = Duration::from_millis(20);

fn tag(name: &str, files: &[&str]) -> String {
    let about = "Send a failed request again";
    call(
        "concept_tag",
        json!({ "name": name, "about": about, "files": files }),
    )
}

fn run_with(reader: &str, scribe: &str) -> LoopTest {
    let actor = |name, turns| Actor {
        name,
        fields: "tools: [read]",
        turns,
    };
    let reads = turn(reader, "I read it.");
    let keeps = turn(scribe, "Kept.");
    let actors = [actor("reader", &reads), actor("scribe", &keeps)];
    LoopTest::start(FAKE_AGENT, SHIP, &actors)
}

fn state_when_it_ends(test: &LoopTest) -> LoopRunState {
    let state = |task: &Task| task.run.as_ref().map(|run| run.state.clone());
    let task = test.until_task(|task| state(task) != Some(LoopRunState::Running));
    state(&task).unwrap()
}

fn done(reader: &str, scribe: &str) -> LoopTest {
    let test = run_with(reader, scribe);
    assert_eq!(state_when_it_ends(&test), LoopRunState::Done);
    test
}

fn assert_refused(test: &LoopTest, arm: &str) {
    let state = state_when_it_ends(test);
    let LoopRunState::Stopped {
        why: LoopStopped::ArmFailed { name, .. },
    } = state
    else {
        panic!("tako took the tag: {state:?}");
    };
    assert_eq!(name, arm);
    assert!(concepts(test).is_empty());
}

fn concepts(test: &LoopTest) -> Vec<Value> {
    let file = test.home.path().join("learner/concepts.json");
    let text = fs::read_to_string(file).unwrap_or_else(|_| "{\"concepts\": []}".to_string());
    let all: Value = serde_json::from_str(&text).unwrap();
    all["concepts"].as_array().unwrap().clone()
}

fn areas_file(test: &LoopTest) -> PathBuf {
    let started = Instant::now();
    loop {
        let mut repos = test.arms.app.list_repos().unwrap().repos;
        if let Some(listed) = repos.pop() {
            let repos = test.home.path().join("repos");
            return repos.join(listed.repo.0).join("areas.json");
        }
        assert!(started.elapsed() < WAIT, "the repo has no ID");
        thread::sleep(POLL);
    }
}

#[test]
fn the_scribe_tags_files_and_the_same_concept_keeps_one_name() {
    let twice = tag("Retries", &["README.md", "src/gone.ts"]) + &tag("re-tries", &["README.md"]);
    let test = done("", &twice);
    let kept = concepts(&test);
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert_eq!(kept[0]["name"], "Retries");
    assert_eq!(kept[0]["about"], "Send a failed request again");
    let areas: Value =
        serde_json::from_str(&fs::read_to_string(areas_file(&test)).unwrap()).unwrap();
    assert_eq!(
        areas["files"],
        json!({"README.md": {"concepts": ["Retries"]}})
    );
}

#[test]
fn no_other_arm_can_tag() {
    let test = run_with(&tag("Retries", &["README.md"]), "");
    assert_refused(&test, "reader");
}

#[test]
fn a_file_that_isnt_in_the_repo_makes_no_concept() {
    let test = run_with("", &tag("Retries", &["../secrets.txt"]));
    assert_refused(&test, "scribe");
}

#[test]
fn reset_forgets_the_concepts() {
    let test = done("", &tag("Retries", &["README.md"]));
    let areas = areas_file(&test);
    assert!(areas.exists());
    test.arms.app.learner_reset().unwrap();
    assert!(!areas.exists());
    assert!(concepts(&test).is_empty());
}
