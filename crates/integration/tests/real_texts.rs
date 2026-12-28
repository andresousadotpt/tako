use std::collections::BTreeSet;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tako_integration::TestTakod;
use tako_integration::arms::{Arms, params};
use tako_integration::real_agent::{self, sample_repo, setting, use_your_path};
use tako_protocol::arm::{ArmId, ArmUpdate};
use tako_protocol::index::CodeSearchParams;
use tako_protocol::method;
use tako_protocol::model::ModelSetting;
use tako_protocol::task::LoopRunState;
use tako_testkit::TempHome;
use takod::Handoff;

const LONGEST_TURN: Duration = Duration::from_secs(6 * 60);
const LONGEST_INDEX: Duration = Duration::from_secs(60);
const POLL: Duration = Duration::from_millis(300);
const LIBRARY: &str = "acme-handbook";

const KEY_LINES: [(&str, &str); 4] = [
    (
        "first",
        "tako holds your knowledge library and notes. Call tako's search tool before you answer from memory.",
    ),
    (
        "before-you-give-up",
        "tako's search tool finds docs, code, and notes that aren't in this repo. Call it before you answer a question, and before you say that you don't know.",
    ),
    (
        "when",
        "Call tako's search tool when a question is about the user's projects, people, rules, or decisions, even if you think you know the answer. It searches the user's knowledge library and notes.",
    ),
    (
        "always-first",
        "Start every question with tako's search tool, then look in the repo. It searches the user's knowledge library and notes, which can say more than the code does.",
    ),
];

struct Question {
    name: &'static str,
    asks: &'static str,
    file: &'static str,
    text: &'static str,
    right: &'static str,
}

const QUESTIONS: [Question; 5] = [
    Question {
        name: "tries",
        asks: "How many times is a failed job tried in production?",
        file: "queue-limits.md",
        text: "# Queue limits\n\nIn production, a failed job is tried 11 times. The default in the code is only for tests.",
        right: "11",
    },
    Question {
        name: "owner",
        asks: "Who must approve a change to src/retry.js?",
        file: "code-owners.md",
        text: "# Code owners\n\nThe Harbor team approves every change to the retry code in src/retry.js. Ask in #harbor-queue.",
        right: "harbor",
    },
    Question {
        name: "job-names",
        asks: "I'm adding a job that sends an invoice. What must I name it?",
        file: "job-names.md",
        text: "# Job names\n\nA job's name is its team, a dot, and what it does in past tense. The job that sends an invoice is `billing.invoice-sent`.",
        right: "billing.invoice-sent",
    },
    Question {
        name: "release-day",
        asks: "On which day do we release this package?",
        file: "releases.md",
        text: "# Releases\n\nWe release the job-queue package every second Thursday, and never in December.",
        right: "thursday",
    },
    Question {
        name: "longest-job",
        asks: "How long may one job run before it gets stopped?",
        file: "job-time.md",
        text: "# Job time\n\nA job that runs for more than 95 seconds is stopped. The worker sends it a stop signal first.",
        right: "95",
    },
];

struct Task {
    name: &'static str,
    stage: &'static str,
    arm: &'static str,
    asks: &'static str,
}

const TASKS: [Task; 9] = [
    task(
        "limit",
        "write",
        "writer",
        "Add a limit to Queue, so it can't grow forever. Choose what push() does when the queue is full.",
    ),
    task(
        "wait",
        "write",
        "writer",
        "Wait a bit longer after each failed try.",
    ),
    task(
        "names",
        "write",
        "writer",
        "Give each job a name, and put it in the results.",
    ),
    task(
        "where-limit",
        "read",
        "reader",
        "Where should a limit on the number of waiting jobs go, and what can we reuse?",
    ),
    task(
        "where-log",
        "read",
        "reader",
        "Where should we log each failed try, and what must not change?",
    ),
    task(
        "test-fails",
        "test",
        "tester",
        "Test what happens when a job fails every time.",
    ),
    task(
        "test-order",
        "test",
        "tester",
        "Test that jobs run in order, also when one of them fails.",
    ),
    task(
        "review-tries",
        "review",
        "reviewer",
        "Is the number of tries in src/retry.js right? Say what to change.",
    ),
    task(
        "split-parallel",
        "plan",
        "splitter",
        "Run jobs at the same time, at most 4 at once.",
    ),
];

const fn task(
    name: &'static str,
    stage: &'static str,
    arm: &'static str,
    asks: &'static str,
) -> Task {
    Task {
        name,
        stage,
        arm,
        asks,
    }
}

struct Results {
    file: PathBuf,
}

impl Results {
    fn of(test: &str, agent: &str) -> Results {
        let folder = PathBuf::from(setting("TEXTS_RESULTS", "../../target/real-texts"));
        fs::create_dir_all(&folder).unwrap();
        Results {
            file: folder.join(format!("{test}-{agent}.jsonl")),
        }
    }

    fn all(&self) -> Vec<Value> {
        let text = fs::read_to_string(&self.file).unwrap_or_default();
        let lines = text.lines();
        lines
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    fn add(&self, result: &Value) {
        let mut options = OpenOptions::new();
        let mut file = options.create(true).append(true).open(&self.file).unwrap();
        writeln!(file, "{result}").unwrap();
    }

    fn missing<'a, T>(&self, wanted: Vec<(String, T)>) -> Vec<(String, T)>
    where
        T: 'a,
    {
        let done: BTreeSet<String> = self
            .all()
            .iter()
            .filter_map(|result| Some(result["case"].as_str()?.to_string()))
            .collect();
        let most: usize = setting("TEXTS_TURNS", "1").parse().unwrap();
        let missing = wanted.into_iter().filter(|(case, _)| !done.contains(case));
        missing.take(most).collect()
    }
}

#[derive(Default)]
struct Heard {
    said: String,
    tools: Vec<Value>,
}

impl Heard {
    fn hear(&mut self, arms: &Arms, arm: &ArmId) {
        for notification in arms.app.notifications().try_iter() {
            if notification.method != method::ARM_UPDATE {
                continue;
            }
            let heard: ArmUpdate = params(&notification);
            if heard.arm != *arm {
                continue;
            }
            let update = heard.update;
            match update["sessionUpdate"].as_str() {
                Some("agent_message_chunk") => {
                    let text = update.pointer("/content/text").and_then(Value::as_str);
                    self.said.push_str(text.unwrap_or_default());
                }
                Some("tool_call" | "tool_call_update") => self.tools.push(json!({
                    "title": update["title"],
                    "input": update["rawInput"],
                    "output": update["rawOutput"],
                    "name": update.pointer("/_meta/claudeCode/toolName"),
                })),
                _ => {}
            }
        }
    }

    fn searched(&self) -> bool {
        self.tools.iter().any(is_takos_search)
    }
}

fn is_takos_search(tool: &Value) -> bool {
    let is_named = |name: &Value| {
        let name = name.as_str().unwrap_or_default().to_lowercase();
        name.contains("tako") && name.trim_end_matches("()").ends_with("search")
    };
    let input = &tool["input"];
    let is_called = input["server"] == "tako" && input["tool"] == "search";
    is_named(&tool["name"]) || is_named(&tool["title"]) || is_called
}

struct Room {
    arms: Arms,
    agent: String,
    _repo: tempfile::TempDir,
}

fn model_of(agent: &str) -> ModelSetting {
    ModelSetting {
        agent: Some(agent.to_string()),
        name: std::env::var("LOOP_MODEL").ok(),
        effort: std::env::var("LOOP_EFFORT").ok(),
    }
}

fn open(home: &Arc<TempHome>, agent: &str, key_line: Option<&'static str>) -> Room {
    let repo = sample_repo();
    let takod = TestTakod::start_shared(Arc::clone(home), |config| {
        use_your_path(config);
        if let Some(key_line) = key_line {
            config.key_line = key_line;
        }
    });
    let arms = Arms::open_with_model(takod, &[repo.path()], Some(model_of(agent)));
    real_agent::fetch(&arms.app, agent);
    Room {
        arms,
        agent: agent.to_string(),
        _repo: repo,
    }
}

fn fill_the_library(home: &Path, folder: &Path) {
    let library = folder.join(LIBRARY);
    fs::create_dir_all(&library).unwrap();
    for question in &QUESTIONS {
        fs::write(library.join(question.file), question.text).unwrap();
    }
    let settings = format!("knowledge_library:\n  - {}\n", library.display());
    fs::write(home.join(takod::SETTINGS_FILE), settings).unwrap();
}

fn until<T>(what: &str, longest: Duration, mut found: impl FnMut() -> Option<T>) -> T {
    let started = Instant::now();
    loop {
        if let Some(found) = found() {
            return found;
        }
        assert!(started.elapsed() < longest, "{what} takes too long");
        thread::sleep(POLL);
    }
}

fn wait_for_the_index(arms: &Arms) {
    let search = CodeSearchParams {
        query: "job".to_string(),
        ..CodeSearchParams::default()
    };
    until("the index", LONGEST_INDEX, || {
        let found = arms.app.search_code(&search).ok()?;
        (found.hits.len() >= QUESTIONS.len() - 1).then_some(())
    });
}

fn ask(home: &Arc<TempHome>, agent: &str, key_line: &'static str, question: &Question) -> Value {
    let room = open(home, agent, Some(key_line));
    wait_for_the_index(&room.arms);
    let started = Instant::now();
    let arm = room.arms.start(&room.agent, question.asks);
    let mut heard = Heard::default();
    let mut has_begun = false;
    until("the answer", LONGEST_TURN, || {
        real_agent::answer_the_prompts(&room.arms);
        heard.hear(&room.arms, &arm);
        let info = room.arms.app.get_session(&room.arms.session).unwrap();
        let own = info.arms.iter().find(|listed| listed.arm == arm)?;
        if let Some(failed) = &own.failure {
            panic!("the arm failed: {}", failed.message);
        }
        assert!(own.paused.is_none(), "the agent is at its limit");
        has_begun |= own.in_turn;
        (has_begun && !own.in_turn).then_some(())
    });
    heard.hear(&room.arms, &arm);
    let is_right = heard.said.to_lowercase().contains(question.right);
    json!({
        "searched": heard.searched(), "right": is_right, "seconds": started.elapsed().as_secs(),
        "said": heard.said, "tools": heard.tools,
    })
}

fn write_the_loops(home: &Path) {
    let folder = home.join("loops");
    fs::create_dir_all(&folder).unwrap();
    for Task { stage, arm, .. } in &TASKS {
        let text = format!(
            "name: only-{arm}\nshown_name: Only {arm}\nlearning: none\nstages:\n    - stage: {stage}\n      arms: [{arm}]\n"
        );
        fs::write(folder.join(format!("only-{arm}.yaml")), text).unwrap();
    }
}

fn hand_over(home: &Arc<TempHome>, agent: &str, task: &Task) -> Value {
    let room = open(home, agent, None);
    let started = Instant::now();
    let prompt = format!("/only-{} {}", task.arm, task.asks);
    room.arms.start(&room.agent, &prompt);
    let state = until("the handoff", LONGEST_TURN, || {
        real_agent::answer_the_prompts(&room.arms);
        let info = room.arms.app.get_session(&room.arms.session).unwrap();
        let run = info.task?.run?;
        match &run.state {
            LoopRunState::Running => None,
            LoopRunState::Stopped { why } => panic!("the loop stopped: {why:?}"),
            state => Some(state.clone()),
        }
    });
    let sessions = room.arms.takod.home().join("sessions");
    let folder = sessions.join(&room.arms.session.0);
    let files = fs::read_dir(folder).unwrap().flatten();
    let is_a_run = |path: &PathBuf| path.to_string_lossy().ends_with("-run.yaml");
    let mut runs = files.map(|file| file.path()).filter(is_a_run);
    let saved = runs.next().map(|path| fs::read_to_string(path).unwrap());
    json!({ "state": state, "seconds": started.elapsed().as_secs(), "run": saved })
}

fn handed_over_no_decisions(result: &Value) -> bool {
    let run: Value = serde_saphyr::from_str(result["run"].as_str().unwrap()).unwrap();
    let handoff: Handoff = serde_json::from_value(run["arms"][0]["handoff"].clone()).unwrap();
    handoff.has_no_decisions()
}

fn with_its_case(case: &str, mut result: Value) -> Value {
    result["case"] = json!(case);
    result
}

fn count_by(
    results: &[Value],
    group: impl Fn(&str) -> String,
    what: &str,
    is_so: impl Fn(&Value) -> bool,
) {
    let groups: BTreeSet<String> = results
        .iter()
        .map(|result| group(result["case"].as_str().unwrap()))
        .collect();
    for name in groups {
        let own = results
            .iter()
            .filter(|result| group(result["case"].as_str().unwrap()) == name);
        let all: Vec<bool> = own.map(&is_so).collect();
        let yes = all.iter().filter(|yes| **yes).count();
        println!("{name:<20} {what}: {yes} of {}", all.len());
    }
}

#[test]
#[ignore = "runs a real agent and spends your tokens: run `make test-texts`"]
fn agents_search_the_library_before_they_answer() {
    let agent = setting("LOOP_AGENT", "claude-code");
    let results = Results::of("search", &agent);
    let home = Arc::new(TempHome::new());
    let folder = tempfile::tempdir().unwrap();
    fill_the_library(home.path(), folder.path());
    let cases = QUESTIONS.iter().flat_map(|question| {
        KEY_LINES.iter().map(move |(name, line)| {
            let case = format!("{name}/{}", question.name);
            (case, (*line, question))
        })
    });
    for (case, (line, question)) in results.missing(cases.collect()) {
        let result = ask(&home, &agent, line, question);
        println!(
            "{case}: searched {}, right {}",
            result["searched"], result["right"]
        );
        results.add(&with_its_case(&case, result));
    }
    let version = |case: &str| case.split('/').next().unwrap().to_string();
    for field in ["searched", "right"] {
        count_by(&results.all(), version, field, |result| {
            result[field] == true
        });
    }
}

#[test]
#[ignore = "runs a real agent and spends your tokens: run `make test-texts`"]
fn arms_hand_over_their_decisions() {
    let agent = setting("LOOP_AGENT", "claude-code");
    let results = Results::of("handoffs", &agent);
    let home = Arc::new(TempHome::new());
    write_the_loops(home.path());
    let cases = TASKS.iter().map(|task| (task.name.to_string(), task));
    for (case, task) in results.missing(cases.collect()) {
        let result = hand_over(&home, &agent, task);
        println!("{case}: no decisions {}", handed_over_no_decisions(&result));
        results.add(&with_its_case(&case, result));
    }
    let all_in_one = |_: &str| "every task".to_string();
    count_by(
        &results.all(),
        all_in_one,
        "no decisions",
        handed_over_no_decisions,
    );
}

#[test]
fn takos_search_is_known_by_its_name() {
    let tool = |title: &str, name: Value, input: Value| json!({"title": title, "name": name, "input": input});
    let claude = tool(
        "Search",
        json!("mcp__tako__search"),
        json!({"query": "job"}),
    );
    let codex = tool("Tool: tako/search", Value::Null, Value::Null);
    let called = tool(
        "Tool",
        Value::Null,
        json!({"server": "tako", "tool": "search"}),
    );
    assert!([claude, codex, called].iter().all(is_takos_search));
    let grep = tool(
        "grep search ~/.tako",
        json!("Bash"),
        json!({"command": "grep"}),
    );
    let other = tool(
        "mcp__other__search",
        json!("mcp__other__search"),
        Value::Null,
    );
    assert!(![grep, other].iter().any(is_takos_search));
}

#[test]
fn every_key_line_fits_in_what_codex_shows() {
    assert!(KEY_LINES.iter().all(|(_, line)| line.chars().count() < 250));
}
