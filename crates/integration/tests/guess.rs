use std::fs;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tako_integration::WAIT;
use tako_integration::arms::rpc_error;
use tako_integration::git::repo_with_readme;
use tako_integration::loops::{Actor, LoopTest, turn};
use tako_protocol::guess::{GuessAnswer, GuessReply, GuessState, GuessedFile, TaskAnswerParams};
use tako_protocol::learner::{Area, LearnerAreaResult, Question};
use tako_protocol::storage::RepoId;
use tako_protocol::task::{CompareOutcome, Confidence, LoopRunState, Task};
use tako_protocol::types::WaitsFor;

use takod::CoachTimes;
use tempfile::TempDir;

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");
const SHIP: &str = "name: ship\nintent: feature\nstages:\n    - stage: read\n      arms: [reader]\n    - stage: predict\n    - stage: write\n      arms: [writer]\n    - stage: compare\n    - stage: keep\n";
const WRITES: &str = "    - write: { path: README.md, text: \"# api\\n\\nNow with retry.\\n\" }\n";
const POLL: Duration = Duration::from_millis(20);

struct Setup {
    test: LoopTest,
    repo: RepoId,
}

impl Setup {
    fn new(loop_file: &str) -> Setup {
        Setup::in_folder(repo_with_readme("# api\n"), loop_file)
    }

    fn in_folder(folder: TempDir, loop_file: &str) -> Setup {
        let reads = turn("", "I read it.");
        let writes = turn(WRITES, "Added retry.");
        let actors = [
            Actor {
                name: "reader",
                fields: "tools: [read]",
                turns: &reads,
            },
            Actor {
                name: "writer",
                fields: "tools: [read, edit]",
                turns: &writes,
            },
        ];
        let coach = CoachTimes::default();
        let test = LoopTest::prepare_in(folder, coach, FAKE_AGENT, loop_file, &actors);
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

    fn with_dial(self, dial: &str) -> Setup {
        let folder = self.test.home.path().join("repos").join(&self.repo.0);
        fs::create_dir_all(&folder).unwrap();
        fs::write(
            folder.join("settings.yaml"),
            format!("learning_dial: {dial}\n"),
        )
        .unwrap();
        self
    }

    fn run(self) -> Setup {
        self.test.arms.start("reader", "/ship Add retry.");
        self
    }

    fn restarted(self) -> Setup {
        Setup {
            test: self.test.restart_takod("writer", ""),
            repo: self.repo,
        }
    }

    fn done(&self) -> Task {
        self.test.until_task(|task| {
            let run = task.run.as_ref();
            run.is_some_and(|run| run.state == LoopRunState::Done)
        })
    }

    fn compared(&self) -> Task {
        self.test.until_task(|task| !task.compares.is_empty())
    }

    fn params(&self, reply: GuessReply) -> TaskAnswerParams {
        TaskAnswerParams {
            session: self.test.arms.session.clone(),
            task: self.test.task().task,
            reply,
            seconds: 9,
        }
    }

    fn reply(&self, reply: GuessReply) {
        let params = self.params(reply);
        self.test.arms.app.answer_guess(&params).unwrap();
    }

    fn files(&self, paths: &[&str]) -> GuessReply {
        let file = |path: &&str| GuessedFile {
            repo: self.repo.clone(),
            path: path.to_string(),
        };
        GuessReply::Guess {
            answer: GuessAnswer::Files {
                files: paths.iter().map(file).collect(),
            },
            confidence: Confidence::Certain,
        }
    }

    fn known(&self) -> LearnerAreaResult {
        let area = Area::Code {
            repo: self.repo.clone(),
            path: "README.md".to_string(),
        };
        self.test.arms.app.learner_area(&area).unwrap()
    }

    fn until_logged(&self, wanted: &str) -> Value {
        let started = Instant::now();
        loop {
            let events = self.test.learner_events();
            if let Some(line) = events.lines().find(|line| line.contains(wanted)) {
                return serde_json::from_str(line).unwrap();
            }
            assert!(started.elapsed() < WAIT, "no {wanted}: {events}");
            thread::sleep(POLL);
        }
    }

    fn until_owed(&self) -> Question {
        let started = Instant::now();
        loop {
            let debt = self.test.arms.app.learner_debt().unwrap();
            if let Some(owed) = debt.skipped.first() {
                return owed.question;
            }
            assert!(started.elapsed() < WAIT, "nothing is in learning debt");
            thread::sleep(POLL);
        }
    }
}

#[test]
fn the_arms_never_wait_for_your_guess() {
    let setup = Setup::new(SHIP).run();
    let task = setup.done();
    let guess = task.open_guess().expect("the question is still open");
    assert_eq!(guess.question, "Which files will this touch?");
    let arms: Vec<_> = task.run.as_ref().unwrap().stages.iter().collect();
    assert!(!task.hides(&arms[0].arms[0].arm));
    assert!(task.hides(&arms[1].arms[0].arm));
    assert!(task.compares.is_empty());
    let sessions = setup.test.arms.app.list_sessions().unwrap().sessions;
    assert_eq!(sessions[0].waits_for, Some(WaitsFor::Guess));

    setup.reply(setup.files(&["README.md"]));
    let compare = setup.compared().compares.remove(0);
    assert_eq!(compare.outcome(), CompareOutcome::Right);
    assert_eq!(compare.by.name, "writer");
    assert_eq!(compare.confidence, Some(Confidence::Certain));
    let started = Instant::now();
    while setup.known().level == 0 {
        assert!(started.elapsed() < WAIT, "the answer moved no level");
        thread::sleep(POLL);
    }
}

#[test]
fn a_gap_shows_the_result_and_lowers_nothing() {
    let setup = Setup::new(SHIP).run();
    setup.done();
    setup.reply(GuessReply::DontKnow);
    let compare = setup.compared().compares.remove(0);
    assert_eq!(compare.outcome(), CompareOutcome::Gap);
    assert_eq!(compare.result.len(), 1);
    assert_eq!(setup.known().level, 0);
}

#[test]
fn a_peek_is_a_skip_and_has_no_compare() {
    let setup = Setup::new(SHIP).run();
    setup.done();
    setup.reply(GuessReply::Peek);
    assert_eq!(setup.until_owed(), Question::Guess);
    assert!(setup.test.task().compares.is_empty());
    let skip = setup.until_logged("skipped");
    assert_eq!(
        (&skip["how"], &skip["seconds"]),
        (&json!("peeked"), &json!(9))
    );
    let session = setup.test.arms.session.0.as_str();
    let made_at = skip["session_made_at"].as_str().unwrap();
    assert_eq!(skip["debt"], format!("{session}-{made_at}-task-1-guess"));
}

#[test]
fn an_answer_counts_once_and_must_fit_the_question() {
    let setup = Setup::new(SHIP).run();
    setup.done();
    let app = &setup.test.arms.app;
    let nothing = app.answer_guess(&setup.params(setup.files(&[])));
    assert!(rpc_error(nothing).message.contains("Say what you think"));
    setup.reply(GuessReply::DontKnow);
    let again = app.answer_guess(&setup.params(setup.files(&["README.md"])));
    assert_eq!(rpc_error(again).message, "This question is closed.");
}

#[test]
fn on_ship_nothing_is_asked_and_the_guess_is_owed() {
    let setup = Setup::new(SHIP).with_dial("ship").run();
    assert_eq!(setup.done().guess, None);
    assert_eq!(setup.until_owed(), Question::Guess);
    let skip = setup.until_logged("skipped");
    assert_eq!(
        (&skip["how"], &skip["seconds"]),
        (&json!("learning_off"), &Value::Null)
    );
}

#[test]
fn a_guess_counts_for_the_concepts_of_its_first_file() {
    let setup = Setup::new(SHIP);
    let folder = setup.test.home.path().join("repos").join(&setup.repo.0);
    fs::create_dir_all(&folder).unwrap();
    let tags = json!({"files": {"README.md": {"concepts": ["Retries"]}}});
    fs::write(folder.join("areas.json"), tags.to_string()).unwrap();
    let setup = setup.run();
    setup.done();
    setup.reply(setup.files(&["README.md"]));
    let answer = setup.until_logged("answered");
    assert_eq!(answer["concepts"], json!(["Retries"]));
}

#[test]
fn code_says_if_it_shipped_with_learning_off() {
    for (dial, is_off) in [("ship", json!(true)), ("balanced", Value::Null)] {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join("README.md"), "# api\n").unwrap();
        let setup = Setup::in_folder(folder, SHIP).with_dial(dial).run();
        let shipped = setup.until_logged("shipped");
        assert_eq!(shipped["learning_off"], is_off, "{dial}");
    }
}

#[test]
fn a_loop_with_no_learning_asks_nothing_even_on_learn() {
    let quiet = format!("{SHIP}learning: none\n");
    let setup = Setup::new(&quiet).with_dial("learn").run();
    assert_eq!(setup.done().guess, None);
}

#[test]
fn a_debug_loop_doesnt_ask_about_files() {
    let debug = SHIP.replace("intent: feature", "intent: debug");
    let setup = Setup::new(&debug).run();
    assert_eq!(setup.done().guess, None);
}

#[test]
fn a_restart_keeps_the_question() {
    let setup = Setup::new(SHIP).run();
    setup.done();
    let setup = setup.restarted();
    let guess = setup.test.task().guess.unwrap();
    assert_eq!(guess.state, GuessState::Open);
    setup.reply(setup.files(&["src/other.ts"]));
    let compare = setup.compared().compares.remove(0);
    assert_eq!(compare.outcome(), CompareOutcome::Surprise);
}
