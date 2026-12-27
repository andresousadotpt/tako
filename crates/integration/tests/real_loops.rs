use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value;
use tako_integration::TestTakod;
use tako_integration::arms::Arms;
use tako_integration::git::{git, new_repo};
use tako_protocol::agent::AgentState;
use tako_protocol::model::ModelSetting;
use tako_protocol::permission::PermissionAsked;
use tako_protocol::session::SessionInfo;
use tako_protocol::task::{LoopRunState, PlanState, Task};
use tako_testkit::TempHome;
use takod::Config;
use takod::agents::env::AgentEnvSetup;

const SAMPLE_REPO: &str = "fixtures/sample-repo";
const LONGEST_LOOP: Duration = Duration::from_secs(20 * 60);
const LONGEST_FETCH: Duration = Duration::from_secs(5 * 60);
const POLL: Duration = Duration::from_millis(500);
const MOST_TIMES_ON: u32 = 3;
const SAFE_COMMANDS: [&str; 13] = [
    "npm test",
    "npm run test",
    "node --test",
    "git status",
    "git diff",
    "git log",
    "git show",
    "ls",
    "cat ",
    "head ",
    "tail ",
    "wc ",
    "grep ",
];
const SAFE_PAGES: [&str; 2] = [
    "https://nodejs.org/",
    "https://raw.githubusercontent.com/nodejs/node/",
];
const TAKO_READS: [&str; 2] = ["tako: search", "tako: read"];
const CHAINS_COMMANDS: [&str; 8] = [";", "&", "|", "`", "$(", ">", "<", "\n"];

struct Case {
    name: &'static str,
    prompt: &'static str,
    your_part: Option<fn(&Path)>,
}

const CASES: [Case; 6] = [
    Case {
        name: "feature",
        prompt: "Add a `limit` option to Queue. When the queue is full, push() returns false and drops the job. Else it returns true.",
        your_part: None,
    },
    Case {
        name: "debug",
        prompt: "drain({ tries: 3 }) runs a job that always fails 4 times. It must run it 3 times.",
        your_part: None,
    },
    Case {
        name: "refactor",
        prompt: "I want to write the loop in src/retry.js as a for loop.",
        your_part: Some(write_the_for_loop),
    },
    Case {
        name: "urgent",
        prompt: "drain() with tries: 0 must not run a job at all.",
        your_part: None,
    },
    Case {
        name: "research",
        prompt: "How does node --test decide which files to run, and does it run them at the same time?",
        your_part: None,
    },
    Case {
        name: "explore",
        prompt: "I'm new in this repo. How does a job get from push() to its result?",
        your_part: None,
    },
];

fn write_the_for_loop(folder: &Path) {
    let text = "export async function retry(job, tries) {\n    let last;\n    for (let tried = 0; tried <= tries; tried += 1) {\n        try {\n            return { ok: true, value: await job() };\n        } catch (error) {\n            last = error;\n        }\n    }\n    return { ok: false, error: last };\n}\n";
    fs::write(folder.join("src/retry.js"), text).unwrap();
}

fn sample_repo() -> tempfile::TempDir {
    let repo = new_repo();
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join(SAMPLE_REPO);
    for file in [
        "README.md",
        "package.json",
        "src/queue.js",
        "src/retry.js",
        "test/queue.test.js",
    ] {
        let copy = repo.path().join(file);
        fs::create_dir_all(copy.parent().unwrap()).unwrap();
        fs::copy(sample.join(file), copy).unwrap();
    }
    git(repo.path(), &["add", "."]);
    git(repo.path(), &["commit", "--quiet", "-m", "Add the queue"]);
    repo
}

fn use_your_path(config: &mut Config) {
    config.agent_env = AgentEnvSetup {
        shell: env::var_os("SHELL").map(PathBuf::from),
        launch_path: env::var_os("PATH").unwrap_or_default(),
        user_home: env::home_dir(),
    };
}

fn setting(name: &str, default: &str) -> String {
    env::var(name).unwrap_or_else(|_| default.to_string())
}

struct Try {
    arms: Arms,
    agent: String,
    started: Instant,
    said: BTreeSet<String>,
}

impl Try {
    fn say(&self, text: &str) {
        println!("{:>5}s  {text}", self.started.elapsed().as_secs());
    }

    fn say_once(&mut self, text: String) {
        if !self.said.contains(&text) {
            self.say(&text);
            self.said.insert(text);
        }
    }

    fn fetch_the_agent(&self) {
        loop {
            let agents = self.arms.app.list_agents().unwrap().agents;
            let own = agents.into_iter().find(|agent| agent.name == self.agent);
            let own = own.expect("no such agent");
            match own.state {
                AgentState::Ready => break,
                AgentState::Fetching => {}
                AgentState::NeedsFetch if own.reason.is_none() => {
                    self.say("fetching the agent");
                    self.arms.app.fetch_agent(&self.agent).unwrap();
                }
                _ => {
                    panic!("{:?}: {:?}", own.state, own.reason)
                }
            }
            assert!(
                self.started.elapsed() < LONGEST_FETCH,
                "the fetch takes too long"
            );
            thread::sleep(POLL);
        }
        self.say("the agent is ready");
    }

    fn info(&self) -> SessionInfo {
        self.arms.app.get_session(&self.arms.session).unwrap()
    }

    fn answer_the_prompts(&mut self) {
        let waiting = self.arms.app.list_permissions(Some(&self.arms.session));
        for asked in waiting.unwrap().permissions {
            let text_at = |pointer: &str| {
                let text = asked.tool_call.pointer(pointer).and_then(Value::as_str);
                text.unwrap_or_default()
            };
            let command = text_at("/rawInput/command");
            let (title, page) = (text_at("/title"), text_at("/rawInput/url"));
            let is_safe = is_safe(command)
                || TAKO_READS.contains(&title)
                || SAFE_PAGES.iter().any(|safe| page.starts_with(safe));
            let answer = if is_safe { "allowed" } else { "REFUSED" };
            self.say(&format!(
                "{} asks, {answer}: {title} {command:?}",
                asked.arm
            ));
            let option = option_to(is_safe, &asked);
            self.arms
                .app
                .answer_permission(&asked.permission, &option)
                .ok();
        }
    }

    fn say_what_changed(&mut self, info: &SessionInfo, task: &Task) {
        let run = task.run.as_ref().unwrap();
        let stages: Vec<String> = run
            .stages
            .iter()
            .map(|stage| format!("{}:{:?}", stage.name, stage.state))
            .collect();
        self.say_once(format!("{:?}  {}", run.state, stages.join(" ")));
        for stage in &run.stages {
            for arm in &stage.arms {
                self.say_once(format!("{} {} {:?}", stage.name, arm.arm, arm.state));
            }
        }
        if let Some(back) = &run.sent_back {
            self.say_once(format!("sent back, round {}: {}", back.round, back.why));
        }
        for failed in info.arms.iter().filter_map(|arm| arm.failure.as_ref()) {
            self.say_once(format!("FAILED {}: {}", failed.arm, failed.message));
        }
    }

    fn until_the_loop_ends(&mut self, case: &Case) {
        let mut times_on = 0;
        loop {
            assert!(
                self.started.elapsed() < LONGEST_LOOP,
                "the loop takes too long"
            );
            self.answer_the_prompts();
            let info = self.info();
            let task = info.task.clone().expect("no loop started");
            self.say_what_changed(&info, &task);
            let session = &self.arms.session;
            match &task.run.as_ref().unwrap().state {
                LoopRunState::Running => {}
                LoopRunState::Done => return,
                LoopRunState::WaitsForGo => {
                    let plan = task.plan.as_ref().unwrap();
                    assert_eq!(plan.state, PlanState::Waiting, "the plan has no steps");
                    for step in &plan.steps {
                        self.say(&format!(
                            "step {}: {} {:?}",
                            step.step.0, step.text, step.size
                        ));
                    }
                    let revision = plan.revision;
                    self.arms
                        .app
                        .start_task(session, &task.task, revision)
                        .unwrap();
                }
                LoopRunState::WaitsForYou { .. } => {
                    let folder = work_folder(&info);
                    if let Some(write) = case.your_part {
                        write(&folder);
                    }
                    self.arms.app.go_on(session, &task.task, None).unwrap();
                }
                LoopRunState::Stopped { why } => {
                    times_on += 1;
                    assert!(times_on <= MOST_TIMES_ON, "the loop stopped: {why:?}");
                    self.arms.app.go_on(session, &task.task, None).unwrap();
                }
            }
            thread::sleep(POLL);
        }
    }

    fn show_the_work(&self) {
        let info = self.info();
        let folders: BTreeMap<PathBuf, ()> = info
            .arms
            .iter()
            .filter_map(|arm| Some((arm.worktree.clone()?, ())))
            .collect();
        for step in info
            .task
            .iter()
            .flat_map(|task| &task.plan)
            .flat_map(|plan| &plan.steps)
        {
            self.say(&format!("step {} ended {:?}", step.step.0, step.state));
        }
        for folder in folders.into_keys() {
            println!("---- diff of {}", folder.display());
            git(&folder, &["add", "--intent-to-add", "."]);
            println!("{}", git(&folder, &["diff", "HEAD"]));
            println!("{}", git(&folder, &["log", "--oneline", "-3"]));
        }
        let run = self
            .arms
            .takod
            .home()
            .join("sessions")
            .join(&self.arms.session.0);
        for file in fs::read_dir(run).into_iter().flatten().flatten() {
            if file.file_name().to_string_lossy().ends_with("-run.yaml") {
                println!("---- the run\n{}", fs::read_to_string(file.path()).unwrap());
            }
        }
    }
}

fn work_folder(info: &SessionInfo) -> PathBuf {
    let mut folders = info.arms.iter().filter_map(|arm| arm.work_folder());
    folders.next().expect("no arm has a folder").to_path_buf()
}

fn is_safe(command: &str) -> bool {
    command
        .replace("2>&1", "")
        .split(" | ")
        .all(|part| is_one_safe_command(part.trim()))
}

fn is_one_safe_command(command: &str) -> bool {
    let starts_safe = SAFE_COMMANDS.iter().any(|safe| command.starts_with(safe));
    starts_safe && !CHAINS_COMMANDS.iter().any(|chain| command.contains(chain))
}

fn option_to(allow: bool, asked: &PermissionAsked) -> String {
    let kind = if allow { "allow_once" } else { "reject_once" };
    let options = asked.options.as_array().expect("no options");
    let option = options.iter().find(|option| option["kind"] == kind);
    let id = option.and_then(|option| option["optionId"].as_str());
    id.expect("no such option").to_string()
}

fn try_a_loop(home: &Arc<TempHome>, case: &Case) {
    println!("\n==== /{} {}", case.name, case.prompt);
    let repo = sample_repo();
    let agent = setting("LOOP_AGENT", "claude-code");
    let model = ModelSetting {
        agent: Some(agent.clone()),
        name: env::var("LOOP_MODEL").ok(),
        effort: env::var("LOOP_EFFORT").ok(),
    };
    let takod = TestTakod::start_shared(Arc::clone(home), use_your_path);
    let mut run = Try {
        arms: Arms::open_with_model(takod, &[repo.path()], Some(model)),
        agent,
        started: Instant::now(),
        said: BTreeSet::new(),
    };
    run.fetch_the_agent();
    let prompt = format!("/{} {}", case.name, case.prompt);
    run.arms.start(&run.agent, &prompt);
    run.until_the_loop_ends(case);
    run.show_the_work();
}

#[test]
#[ignore = "runs real agents and spends your tokens: run `make test-loops LOOPS=debug`"]
fn default_loops_run_with_a_real_agent() {
    let home = Arc::new(TempHome::new());
    let wanted = setting("LOOPS", "");
    let wanted: Vec<&str> = wanted.split_whitespace().collect();
    assert!(!wanted.is_empty(), "say which loops to run in LOOPS");
    for name in wanted {
        let case = CASES.iter().find(|case| case.name == name);
        try_a_loop(&home, case.expect("no such loop"));
    }
}

#[test]
fn only_commands_that_read_or_test_are_safe() {
    assert!(is_safe("npm test"));
    assert!(is_safe("git diff HEAD"));
    assert!(is_safe("npm test 2>&1 | tail -20"));
    assert!(!is_safe("npm test | sh"));
    assert!(!is_safe("rm -rf src"));
    assert!(!is_safe("npm test && rm -rf src"));
    assert!(!is_safe("cat README.md > src/queue.js"));
    assert!(!is_safe("ls $(rm -rf src)"));
    assert!(!is_safe(""));
}
