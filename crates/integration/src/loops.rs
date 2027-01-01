use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tako_protocol::arm::ArmId;
use tako_protocol::task::{StepState, Task};
use tako_testkit::TempHome;
use takod::{CoachTimes, Config};

use crate::arms::{Arms, FakeAgent, script_path, write_agents};
use crate::git::repo_with_readme;
use crate::{TestTakod, WAIT};

pub const TASK: &str = "Add retry to the sync client.";

pub const HOME: &str = "{home}";

const REQUESTS: &str = "requests:\n    command: [/rawInput/command]\n    url: [/rawInput/url]\n";
const POLL: Duration = Duration::from_millis(20);
const OPENS: &str = "    - expect:\n          method: initialize\n          reply: { agentCapabilities: { loadSession: true, mcpCapabilities: { http: true } } }\n    - expect: session/";

pub struct Actor<'a> {
    pub name: &'a str,
    pub fields: &'a str,
    pub turns: &'a str,
}

#[derive(Clone, Copy)]
enum WorksIn {
    TheRepo,
    NoFolder,
}

pub struct LoopTest {
    pub arms: Arms,
    pub home: Arc<TempHome>,
    pub repo: tempfile::TempDir,
    other_repo: Option<tempfile::TempDir>,
    setup: Setup,
}

#[derive(Clone, Copy)]
struct Setup {
    works_in: WorksIn,
    coach: CoachTimes,
    change: fn(&mut Config),
}

pub fn turn(inside: &str, summary: &str) -> String {
    format!(
        "    - expect: session/prompt\n{inside}    - handoff: {{ summary: {summary}, decisions: [], files: [] }}\n    - end_turn\n"
    )
}

pub fn call(name: &str, arguments: Value) -> String {
    format!("    - call_tool: {{ name: {name}, arguments: {arguments} }}\n")
}

pub fn two_steps() -> String {
    let add = |text: &str| call("step_add", json!({ "text": text, "size": "small" }));
    turn(
        &(add("Wrap push in a retry") + &add("Test the retry")),
        "Two steps.",
    )
}

pub fn verdict(passed: bool, why: &str) -> String {
    let result = call("result_set", json!({ "passed": passed, "why": why }));
    turn(&result, "I read the diff.")
}

fn script(home: &Path, agent: &str, opens: &str, turns: &str) -> String {
    let log = json!(home.join(format!("{agent}.jsonl")).display().to_string());
    let turns = turns.replace(HOME, &home.display().to_string());
    format!("log: {log}\nsteps:\n{OPENS}{opens}\n{turns}")
}

fn open(home: &Arc<TempHome>, repos: &[&Path], setup: Setup) -> Arms {
    let takod = TestTakod::start_shared(Arc::clone(home), |config| {
        config.coach = setup.coach;
        config.shipped_agents = Vec::new();
        (setup.change)(config);
    });
    match setup.works_in {
        WorksIn::TheRepo => Arms::open(takod, repos),
        WorksIn::NoFolder => Arms::open(takod, &[]),
    }
}

fn paths<'a>(repo: &'a tempfile::TempDir, other: Option<&'a tempfile::TempDir>) -> Vec<&'a Path> {
    [Some(repo), other]
        .into_iter()
        .flatten()
        .map(|repo| repo.path())
        .collect()
}

impl LoopTest {
    pub fn start(fake_agent: &str, loop_file: &str, actors: &[Actor]) -> LoopTest {
        let test = LoopTest::prepare(fake_agent, loop_file, actors);
        test.arms.start(actors[0].name, &format!("/ship {TASK}"));
        test
    }

    pub fn prepare(fake_agent: &str, loop_file: &str, actors: &[Actor]) -> LoopTest {
        LoopTest::prepare_with(CoachTimes::default(), fake_agent, loop_file, actors)
    }

    pub fn prepare_with(
        coach: CoachTimes,
        fake_agent: &str,
        loop_file: &str,
        actors: &[Actor],
    ) -> LoopTest {
        let repo = repo_with_readme("# api\n");
        LoopTest::prepare_in(repo, coach, fake_agent, loop_file, actors)
    }

    pub fn prepare_in(
        repo: tempfile::TempDir,
        coach: CoachTimes,
        fake_agent: &str,
        loop_file: &str,
        actors: &[Actor],
    ) -> LoopTest {
        LoopTest::prepare_changed(repo, coach, |_| {}, fake_agent, loop_file, actors)
    }

    pub fn prepare_changed(
        repo: tempfile::TempDir,
        coach: CoachTimes,
        change: fn(&mut Config),
        fake_agent: &str,
        loop_file: &str,
        actors: &[Actor],
    ) -> LoopTest {
        let setup = Setup {
            works_in: WorksIn::TheRepo,
            coach,
            change,
        };
        LoopTest::set_up(repo, setup, fake_agent, loop_file, actors)
    }

    pub fn prepare_with_no_folder(fake_agent: &str, loop_file: &str, actors: &[Actor]) -> LoopTest {
        let setup = Setup {
            works_in: WorksIn::NoFolder,
            coach: CoachTimes::default(),
            change: |_| {},
        };
        let repo = repo_with_readme("# api\n");
        LoopTest::set_up(repo, setup, fake_agent, loop_file, actors)
    }

    pub fn prepare_in_two_repos(
        repos: [tempfile::TempDir; 2],
        fake_agent: &str,
        loop_file: &str,
        actors: &[Actor],
    ) -> LoopTest {
        let setup = Setup {
            works_in: WorksIn::TheRepo,
            coach: CoachTimes::default(),
            change: |_| {},
        };
        let [repo, other] = repos;
        LoopTest::set_up_in(repo, Some(other), setup, fake_agent, loop_file, actors)
    }

    fn set_up(
        repo: tempfile::TempDir,
        setup: Setup,
        fake_agent: &str,
        loop_file: &str,
        actors: &[Actor],
    ) -> LoopTest {
        LoopTest::set_up_in(repo, None, setup, fake_agent, loop_file, actors)
    }

    fn set_up_in(
        repo: tempfile::TempDir,
        other_repo: Option<tempfile::TempDir>,
        setup: Setup,
        fake_agent: &str,
        loop_file: &str,
        actors: &[Actor],
    ) -> LoopTest {
        let home = Arc::new(TempHome::new());
        let scripts: Vec<String> = actors
            .iter()
            .map(|actor| script(home.path(), actor.name, "new", actor.turns))
            .collect();
        let agents: Vec<FakeAgent> = actors
            .iter()
            .zip(&scripts)
            .map(|(actor, script)| FakeAgent {
                name: actor.name,
                script,
                extra: REQUESTS,
            })
            .collect();
        write_agents(home.path(), Path::new(fake_agent), &agents);
        for folder in ["arms", "loops"] {
            fs::create_dir_all(home.path().join(folder)).unwrap();
        }
        for Actor { name, fields, .. } in actors {
            let file = format!(
                "name: {name}\n{fields}\nmodel: {{ agent: {name} }}\nprompt: You are the {name}.\n"
            );
            fs::write(home.path().join(format!("arms/{name}.yaml")), file).unwrap();
        }
        fs::write(home.path().join("loops/ship.yaml"), loop_file).unwrap();
        LoopTest {
            arms: open(&home, &paths(&repo, other_repo.as_ref()), setup),
            home,
            repo,
            other_repo,
            setup,
        }
    }

    pub fn restart_takod(self, agent: &str, turns: &str) -> LoopTest {
        self.set_script(agent, "load", turns);
        let LoopTest {
            arms,
            home,
            repo,
            other_repo,
            setup,
        } = self;
        drop(arms);
        LoopTest {
            arms: open(&home, &paths(&repo, other_repo.as_ref()), setup),
            home,
            repo,
            other_repo,
            setup,
        }
    }

    pub fn set_turns(&self, agent: &str, turns: &str) {
        self.set_script(agent, "new", turns);
    }

    fn set_script(&self, agent: &str, opens: &str, turns: &str) {
        let home = self.home.path();
        fs::write(script_path(home, agent), script(home, agent, opens, turns)).unwrap();
    }

    pub fn task(&self) -> Task {
        let got = self.arms.app.get_session(&self.arms.session).unwrap();
        got.task.expect("the session has no task")
    }

    pub fn press_go(&self) {
        self.until_run_has("waits_for_go");
        let task = self.task();
        let revision = task.plan.unwrap().revision;
        let app = &self.arms.app;
        app.start_task(&self.arms.session, &task.task, revision)
            .unwrap();
    }

    pub fn go_on(&self) {
        let task = self.task().task;
        self.arms
            .app
            .go_on(&self.arms.session, &task, None)
            .unwrap();
    }

    pub fn step_states(&self) -> Vec<StepState> {
        let plan = self.task().plan.unwrap();
        plan.steps.iter().map(|step| step.state).collect()
    }

    pub fn run_file(&self) -> String {
        let session = self.home.path().join("sessions").join(&self.arms.session.0);
        fs::read_to_string(session.join("task-1-run.yaml")).unwrap_or_default()
    }

    pub fn until_run_has(&self, wanted: &str) {
        let started = Instant::now();
        while !self.run_file().contains(wanted) {
            assert!(
                started.elapsed() < WAIT,
                "the run never had {wanted}:\n{}",
                self.run_file()
            );
            thread::sleep(POLL);
        }
    }

    pub fn until_task(&self, is_so: impl Fn(&Task) -> bool) -> Task {
        let started = Instant::now();
        loop {
            let task = self.task();
            if is_so(&task) {
                return task;
            }
            assert!(
                started.elapsed() < WAIT,
                "the task never got there: {task:?}"
            );
            thread::sleep(POLL);
        }
    }

    pub fn until_answered(&self) -> String {
        let deadline = Instant::now() + WAIT;
        loop {
            let events = self.learner_events();
            if events.contains("answered") {
                return events;
            }
            assert!(Instant::now() < deadline, "no answer is saved: {events}");
            thread::sleep(POLL);
        }
    }

    pub fn learner_events(&self) -> String {
        let mut found = String::new();
        let mut folders = vec![self.home.path().to_path_buf()];
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    folders.push(path);
                } else if path.ends_with("events.jsonl") {
                    found.push_str(&std::fs::read_to_string(path).unwrap());
                }
            }
        }
        found
    }

    pub fn prompts(&self, agent: &str) -> Vec<String> {
        let log = fs::read_to_string(self.home.path().join(format!("{agent}.jsonl")));
        log.unwrap_or_default()
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
            .filter(|request| request["method"] == "session/prompt")
            .map(|request| {
                let text = &request["params"]["prompt"][0]["text"];
                text.as_str().unwrap().to_string()
            })
            .collect()
    }

    pub fn until_prompted(&self, agent: &str) {
        let started = Instant::now();
        while self.prompts(agent).is_empty() {
            assert!(started.elapsed() < WAIT, "{agent} never got a prompt");
            thread::sleep(POLL);
        }
    }

    pub fn arm_of(&self, agent: &str) -> ArmId {
        let got = self.arms.app.get_session(&self.arms.session).unwrap();
        let arm = got.arms.into_iter().find(|arm| arm.agent == agent);
        arm.expect("no arm of this agent").arm
    }
}
