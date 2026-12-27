use std::cell::Cell;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tako_integration::arms::{Arms, FakeAgent, params, rpc_error, write_agents};
use tako_integration::git::repo_with_readme;
use tako_integration::loops::{Actor, LoopTest};
use tako_integration::{TestTakod, WAIT};
use tako_protocol::arm::{ArmId, ArmStarted};
use tako_protocol::definition::DefinitionPlace;
use tako_protocol::loop_change::{LoopChange, LoopChangeParams, LoopEdit, LoopReadParams};
use tako_protocol::loop_file::{LoopEntry, LoopFileContent};
use tako_protocol::task::{LoopSource, PlanState, Task, TaskId};
use tako_protocol::{Notification, code, method};
use tako_testkit::TempHome;

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");
const TASK: &str = "Add retry to the sync client.";
const TWO_TURNS: &str = "    - expect: initialize\n    - expect: session/new\n    - expect: session/prompt\n    - handoff:\n          summary: The retry goes in client.rs.\n          decisions: [Retry only on 429.]\n          files: []\n    - end_turn\n    - expect: session/prompt\n    - text: Done.\n    - end_turn\n";
const CAREFUL: &str = "name: careful\nstages:\n    - stage: read\n      arms: [reader, researcher]\n    - gate: check\n      text: Look first.\n    - stage: write\n      arms: [writer]\n";

struct Setup {
    arms: Arms,
    home: Arc<TempHome>,
    log: PathBuf,
    repo: tempfile::TempDir,
}

fn setup(steps: &str) -> Setup {
    setup_with(steps, "")
}

fn setup_with(steps: &str, settings: &str) -> Setup {
    let home = Arc::new(TempHome::new());
    let log = home.path().join("requests.jsonl");
    let script = format!("log: {}\nsteps:\n{steps}", json!(log.display().to_string()));
    let agent = FakeAgent {
        name: "fake",
        script: &script,
        extra: "",
    };
    write_agents(home.path(), Path::new(FAKE_AGENT), &[agent]);
    let loops = home.path().join("loops");
    fs::create_dir_all(&loops).unwrap();
    fs::write(loops.join("careful.yaml"), CAREFUL).unwrap();
    fs::write(home.path().join("settings.yaml"), settings).unwrap();
    let repo = repo_with_readme("# api\n");
    let takod = TestTakod::start_shared(Arc::clone(&home), |config| {
        config.shipped_agents = Vec::new();
    });
    Setup {
        arms: Arms::open(takod, &[repo.path()]),
        home,
        log,
        repo,
    }
}

impl Setup {
    fn until(&self, started: usize, ended: usize) -> Vec<ArmStarted> {
        let (starts, ends) = (Cell::new(0), Cell::new(0));
        let is_enough = |notification: &Notification| {
            match notification.method.as_str() {
                method::ARM_STARTED => starts.set(starts.get() + 1),
                method::ARM_TURN_ENDED => ends.set(ends.get() + 1),
                _ => {}
            }
            starts.get() >= started && ends.get() >= ended
        };
        let seen = self.arms.until(is_enough);
        seen.iter()
            .filter(|notification| notification.method == method::ARM_STARTED)
            .map(params)
            .collect()
    }

    fn task(&self) -> Task {
        let got = self.arms.app.get_session(&self.arms.session).unwrap();
        got.task.expect("the session has no task")
    }

    fn prompts(&self) -> Vec<String> {
        let log = fs::read_to_string(&self.log).unwrap();
        log.lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
            .filter(|request| request["method"] == "session/prompt")
            .map(|request| {
                let text = &request["params"]["prompt"][0]["text"];
                text.as_str().unwrap().to_string()
            })
            .collect()
    }

    fn run_file(&self) -> String {
        let session = self.home.path().join("sessions").join(&self.arms.session.0);
        fs::read_to_string(session.join("task-1-run.yaml")).unwrap()
    }
}

fn wait_until(is_so: impl Fn() -> bool) {
    let started = Instant::now();
    while !is_so() {
        assert!(started.elapsed() < WAIT, "it never happened");
        thread::sleep(Duration::from_millis(20));
    }
}

fn thread_of(setup: &Setup, arm: &ArmId) -> Vec<Value> {
    setup.arms.app.arm_history(arm).unwrap().updates
}

#[test]
fn a_loop_named_in_the_prompt_runs_its_stages_and_waits_at_its_gate() {
    let setup = setup(TWO_TURNS);
    let first = setup.arms.start("fake", &format!("/careful {TASK}"));
    let readers = setup.until(2, 2);
    assert!(readers.iter().any(|reader| reader.arm == first));
    assert_eq!(readers[0].folder, readers[1].folder);
    assert!(readers[0].folder.ends_with("writer-1"));

    let task = setup.task();
    let plan = task.plan.unwrap();
    assert_eq!(task.prompt, TASK);
    assert_eq!(
        (plan.loop_choice.runs.as_str(), plan.state),
        ("careful", PlanState::Approved)
    );
    assert_eq!(plan.loop_choice.levels[0].from, LoopSource::Task);
    let names: Vec<&str> = plan.arms.iter().map(|arm| arm.name.as_str()).collect();
    assert_eq!(names, ["Reader", "Researcher", "Writer"]);

    go_on_when_it_waits(&setup, &task.task);
    let writer = setup.until(1, 1).remove(0);
    assert_eq!(writer.folder, readers[0].folder);

    let prompts = setup.prompts();
    assert_eq!(prompts.len(), 3);
    assert!(prompts[2].contains("You are the Writer."));
    assert!(prompts[2].contains("<handoff from=\"Reader\">"));
    assert!(prompts[2].contains("<handoff from=\"Researcher\">"));
    assert!(prompts[2].contains("- Retry only on 429."));
    assert!(!prompts[0].contains("<handoff from="));

    let thread = thread_of(&setup, &writer.arm);
    assert_eq!(thread[0]["content"]["text"], TASK);
}

fn go_on_when_it_waits(setup: &Setup, task: &TaskId) {
    wait_until(|| setup.run_file().contains("waits_for_you"));
    setup
        .arms
        .app
        .go_on(&setup.arms.session, task, None)
        .unwrap();
}

#[test]
fn a_loop_you_change_on_the_canvas_runs_like_one_you_wrote() {
    let setup = setup(TWO_TURNS);
    let app = &setup.arms.app;
    let path = setup.home.path().join("loops/careful.yaml");
    let (name, place) = ("careful".to_string(), DefinitionPlace::Yours { path });
    let params = LoopReadParams {
        name: name.clone(),
        place: place.clone(),
    };
    let read = app.read_loop(&params).unwrap();
    let LoopFileContent::Loop(fields) = read.content else {
        panic!("the loop has no mistake");
    };
    let LoopEntry::Stage(mut stage) = fields.entries[0].clone() else {
        panic!("the loop starts with a stage");
    };
    stage.arms.push("splitter".to_string());
    let entry = LoopEntry::Stage(stage);
    let change = LoopChange::Set { at: 0, entry };
    let saved = app
        .change_loop(&LoopChangeParams {
            name,
            place,
            hash: read.hash,
            edit: LoopEdit::Change { change },
        })
        .unwrap();
    let by_hand = CAREFUL.replace("[reader, researcher]", "[reader, researcher, splitter]");
    assert_eq!(saved.text, by_hand);

    setup.arms.start("fake", &format!("/careful {TASK}"));
    assert_eq!(setup.until(3, 3).len(), 3);
    wait_until(|| setup.run_file().contains("waits_for_you"));
}

#[test]
fn a_name_that_no_loop_has_goes_to_the_agent() {
    let setup = setup(TWO_TURNS);
    setup.arms.start("fake", "/review the diff");
    setup.until(1, 1);

    assert_eq!(setup.prompts(), ["/review the diff"]);
    assert!(
        setup
            .arms
            .app
            .get_session(&setup.arms.session)
            .unwrap()
            .task
            .is_none()
    );
}

#[test]
fn a_loop_needs_a_task_and_runs_alone() {
    let setup = setup(TWO_TURNS);
    let start = |prompt: &str| {
        setup
            .arms
            .app
            .start_arm(&setup.arms.params(None, "fake", prompt))
    };

    let no_task = rpc_error(start("/careful"));
    assert_eq!(no_task.code, code::INVALID_REQUEST);
    assert_eq!(no_task.message, "Say what to do after /careful.");

    start(&format!("/careful {TASK}")).unwrap();
    let second = rpc_error(start("/careful Something else"));
    assert!(
        second
            .message
            .starts_with("A loop already runs in this session.")
    );
}

#[test]
fn a_loop_with_every_arm_off_makes_no_worktree() {
    let setup = setup_with(TWO_TURNS, "arms_off: [reader, researcher, writer]\n");
    let params = setup.arms.params(None, "fake", &format!("/careful {TASK}"));

    let error = rpc_error(setup.arms.app.start_arm(&params));

    assert_eq!(error.message, "Every arm in this loop is off.");
    let worktrees = setup.repo.path().join(".git/worktrees");
    assert!(!worktrees.exists());
}

#[test]
fn your_default_loop_is_in_the_list_and_auto_goes_past_it_for_one_task() {
    let setup = setup_with(TWO_TURNS, "default_loop: careful\n");
    let folders = vec![setup.repo.path().to_path_buf()];
    let listed = setup.arms.app.list_loops(folders).unwrap();
    assert_eq!(listed.runs_by_default.as_deref(), Some("careful"));

    setup
        .arms
        .start("fake", "/auto Add retry to the sync client.");
    setup.until(1, 1);

    let got = setup.arms.app.get_session(&setup.arms.session).unwrap();
    assert!(got.task.is_none_or(|task| task.run.is_none()));
    assert_eq!(setup.prompts(), [TASK]);
}

#[test]
fn only_an_arm_that_hands_over_no_decisions_to_a_later_stage_is_marked() {
    let ship = "name: ship\nstages:\n    - stage: read\n      arms: [reader]\n    - stage: write\n      arms: [maker]\n    - stage: review\n      arms: [judge]\n";
    let hands_over = |decisions: &str| {
        format!(
            "    - expect: session/prompt\n    - handoff: {{ summary: Done., decisions: [{decisions}], files: [] }}\n    - end_turn\n"
        )
    };
    let (none, one, empty) = (
        hands_over("None."),
        hands_over("Retry on 429."),
        hands_over(""),
    );
    let actor = |name, turns| Actor {
        name,
        fields: "tools: [read]",
        turns,
    };
    let test = LoopTest::start(
        FAKE_AGENT,
        ship,
        &[
            actor("reader", &none),
            actor("maker", &one),
            actor("judge", &empty),
        ],
    );

    test.until_run_has("is: done");

    let run = test.task().run.unwrap();
    let marks: Vec<bool> = run
        .stages
        .iter()
        .flat_map(|stage| &stage.arms)
        .map(|arm| arm.handed_over_no_decisions)
        .collect();
    assert_eq!(marks, [true, false, false]);
}
