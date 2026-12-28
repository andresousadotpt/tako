use std::fs;
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use tako_integration::arms::{params, rpc_error};
use tako_integration::loops::{Actor, LoopTest, turn};
use tako_integration::{WAIT, next_notification_named};
use tako_protocol::learner::{
    Area, LearnerAreaResult, LearnerChanged, LearnerKnowParams, LearnerReadParams,
    LearnerWroteParams,
};
use tako_protocol::storage::RepoId;
use tako_protocol::{code, method};

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");
const SHIP: &str = "name: ship\nintent: feature\nstages:\n    - stage: read\n      arms: [reader]\n    - stage: write\n      arms: [writer]\n";
const POLL: Duration = Duration::from_millis(20);

struct Setup {
    test: LoopTest,
    repo: RepoId,
}

impl Setup {
    fn new() -> Setup {
        let done = turn("", "Done.");
        let actor = |name| Actor {
            name,
            fields: "tools: [read]",
            turns: &done,
        };
        let test = LoopTest::prepare(FAKE_AGENT, SHIP, &[actor("reader"), actor("writer")]);
        let started = Instant::now();
        let repo = loop {
            let mut repos = test.arms.app.list_repos().unwrap().repos;
            if let Some(listed) = repos.pop() {
                break listed.repo;
            }
            assert!(started.elapsed() < WAIT, "the repo has no ID");
            thread::sleep(POLL);
        };
        Setup { test, repo }
    }

    fn know(&self, path: &str, undo: bool) {
        let params = LearnerKnowParams {
            repo: self.repo.clone(),
            path: path.to_string(),
            undo,
        };
        self.test.arms.app.learner_know(&params).unwrap();
    }

    fn area(&self, path: &str) -> LearnerAreaResult {
        let area = Area::Code {
            repo: self.repo.clone(),
            path: path.to_string(),
        };
        self.test.arms.app.learner_area(&area).unwrap()
    }

    fn read(&self, path: &str) {
        let params = LearnerReadParams {
            session: self.test.arms.session.clone(),
            repo: self.repo.clone(),
            path: path.to_string(),
        };
        self.test.arms.app.learner_read(&params).unwrap();
    }

    fn wrote(&self, path: &str, lines: u32) {
        let params = LearnerWroteParams {
            session: self.test.arms.session.clone(),
            repo: self.repo.clone(),
            path: path.to_string(),
            lines,
        };
        self.test.arms.app.learner_wrote(&params).unwrap();
    }

    fn lines_in_the_log(&self) -> usize {
        let log = fs::read_to_string(self.folder().join("events.jsonl"));
        log.unwrap().lines().count()
    }

    fn changed(&self) -> LearnerChanged {
        let client = &self.test.arms.app;
        params(&next_notification_named(client, method::LEARNER_CHANGED))
    }

    fn folder(&self) -> PathBuf {
        self.test.home.path().join("repos").join(&self.repo.0)
    }
}

#[test]
fn what_you_say_you_know_changes_who_plays() {
    let setup = Setup::new();
    assert_eq!(setup.area("README.md").level, 0);
    setup.know("README.md", false);
    assert_eq!(setup.changed().repos, vec![setup.repo.clone()]);
    let area = setup.area("README.md");
    assert_eq!((area.level, area.is_known), (4, true));

    setup
        .test
        .arms
        .start("reader", "/auto Fix a typo in README.md");
    let plan = setup.test.task().plan.unwrap();
    assert!(plan.found.known, "{plan:?}");
    assert_eq!(plan.found.area.as_deref(), Some("README.md"));
}

#[test]
fn taking_it_back_makes_the_area_new() {
    let setup = Setup::new();
    setup.know("", false);
    setup.know("", true);
    let area = setup.area("README.md");
    assert_eq!((area.level, area.is_known), (0, false));
}

#[test]
fn a_path_the_repo_doesnt_have_is_not_found() {
    let setup = Setup::new();
    let params = LearnerKnowParams {
        repo: setup.repo.clone(),
        path: "src/gone/".to_string(),
        undo: false,
    };
    let error = rpc_error(setup.test.arms.app.learner_know(&params));
    assert_eq!(error.code, code::NOT_FOUND);
}

#[test]
fn a_log_you_change_by_hand_counts_at_once() {
    let setup = Setup::new();
    setup.know("README.md", false);
    setup.changed();
    fs::write(setup.folder().join("events.jsonl"), "").unwrap();
    let started = Instant::now();
    while setup.area("README.md").level != 0 {
        assert!(started.elapsed() < WAIT, "takod didn't read the log again");
        thread::sleep(POLL);
    }
}

#[test]
fn reading_and_writing_move_the_level() {
    let setup = Setup::new();
    setup.read("README.md");
    assert_eq!(setup.area("README.md").level, 1);
    setup.wrote("README.md", 12);
    assert_eq!(setup.area("README.md").level, 2);
}

#[test]
fn reading_the_same_file_twice_is_one_line() {
    let setup = Setup::new();
    setup.read("README.md");
    setup.read("README.md");
    assert_eq!(setup.lines_in_the_log(), 1);
}

#[test]
fn a_path_that_leaves_the_repo_is_refused() {
    let setup = Setup::new();
    for path in ["../secret", "/etc/hosts", ""] {
        let params = LearnerReadParams {
            session: setup.test.arms.session.clone(),
            repo: setup.repo.clone(),
            path: path.to_string(),
        };
        let error = rpc_error(setup.test.arms.app.learner_read(&params));
        assert_eq!(error.code, code::INVALID_PARAMS, "{path}");
    }
}
