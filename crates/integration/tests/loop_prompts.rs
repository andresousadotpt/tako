use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tako_integration::arms::{Arms, FakeAgent, script_path, write_agents};
use tako_integration::git::repo_with_readme;
use tako_integration::{TestTakod, WAIT};
use tako_protocol::arm::{ArmId, ArmPaused};
use tako_protocol::method;
use tako_testkit::TempHome;

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");
const SHIPPED_PROFILES: [&str; 2] = [
    include_str!("../../takod/agents/claude-code.yaml"),
    include_str!("../../takod/agents/codex.yaml"),
];
const SHAPES_THE_AGENT_SESSION: [&str; 3] = ["search_tools_meta:", "deny:", "without_mcp:"];
const TAKES_A_SYSTEM_PROMPT: &str = "{ agentCapabilities: { loadSession: true, mcpCapabilities: { http: true }, sessionCapabilities: { systemPrompt: {} } } }";
const TAKES_NO_SYSTEM_PROMPT: &str = "{ agentCapabilities: { mcpCapabilities: { http: true } } }";
const ONE_TURN: &str = "    - expect: session/new\n    - expect: session/prompt\n    - end_turn\n";
const RATE_LIMITED: &str = "    - expect: session/new\n    - expect: session/prompt\n    - error:\n          code: -32003\n          message: Rate limit reached\n          data: { resetsAt: \"2999-01-01T00:00:00Z\" }\n";
const LOADS: &str = "    - expect: session/load\n    - expect: session/prompt\n    - end_turn\n";
const HANDOFF_RULE: &str = "# Your handoff";
const ROLE: &str = "# Your role";

struct Started {
    arms: Arms,
    home: Arc<TempHome>,
    repo: tempfile::TempDir,
    first: ArmId,
}

fn script(home: &Path, capabilities: &str, turns: &str) -> String {
    let log = json!(log_path(home).display().to_string());
    format!(
        "log: {log}\nsteps:\n    - expect:\n          method: initialize\n          reply: {capabilities}\n{turns}"
    )
}

fn log_path(home: &Path) -> PathBuf {
    home.join("requests.jsonl")
}

fn open(home: &Arc<TempHome>, repo: &Path) -> Arms {
    let takod = TestTakod::start_shared(Arc::clone(home), |config| {
        config.shipped_agents = Vec::new();
    });
    Arms::open(takod, &[repo])
}

fn start_a_loop(arms: &[&str], capabilities: &str, turns: &str, profile: &str) -> Started {
    let home = Arc::new(TempHome::new());
    let agent = FakeAgent {
        name: "fake",
        script: &script(home.path(), capabilities, turns),
        extra: profile,
    };
    write_agents(home.path(), Path::new(FAKE_AGENT), &[agent]);
    for folder in ["arms", "loops"] {
        fs::create_dir_all(home.path().join(folder)).unwrap();
    }
    for name in arms {
        let file = format!("name: {name}\ntools: [read, edit, run]\nprompt: You are the {name}.\n");
        fs::write(home.path().join(format!("arms/{name}.yaml")), file).unwrap();
    }
    let ship = format!(
        "name: ship\nstages:\n    - stage: write\n      arms: [{}]\n",
        arms.join(", ")
    );
    fs::write(home.path().join("loops/ship.yaml"), ship).unwrap();
    let repo = repo_with_readme("# api\n");
    let arms = open(&home, repo.path());
    let first = arms.start("fake", "/ship Add retry.");
    Started {
        arms,
        home,
        repo,
        first,
    }
}

impl Started {
    fn restart(self, turns: &str) -> Started {
        let Started {
            arms,
            home,
            repo,
            first,
        } = self;
        drop(arms);
        let script = script(home.path(), TAKES_A_SYSTEM_PROMPT, turns);
        fs::write(script_path(home.path(), "fake"), script).unwrap();
        Started {
            arms: open(&home, repo.path()),
            home,
            repo,
            first,
        }
    }

    fn until_asked(&self, method: &str, times: usize) -> Vec<Value> {
        let started = Instant::now();
        loop {
            let log = fs::read_to_string(log_path(self.home.path())).unwrap_or_default();
            let asked: Vec<Value> = log
                .lines()
                .filter_map(|line| serde_json::from_str::<Value>(line).ok())
                .filter(|request| request["method"] == method)
                .map(|request| request["params"].clone())
                .collect();
            if asked.len() >= times {
                return asked;
            }
            assert!(
                started.elapsed() < WAIT,
                "{method} came {} times",
                asked.len()
            );
            thread::sleep(Duration::from_millis(20));
        }
    }
}

fn prompt_of(params: &Value) -> &str {
    params["prompt"][0]["text"].as_str().unwrap()
}

fn above_the_role(params: &Value) -> &str {
    prompt_of(params).split_once(ROLE).unwrap().0
}

fn system_prompt_of(params: &Value) -> &str {
    params["systemPrompt"]["content"][0]["text"]
        .as_str()
        .unwrap()
}

fn what_shapes_the_agent_session(shipped: &str) -> String {
    let mut is_kept = false;
    let mut kept = String::new();
    for line in shipped.lines() {
        if !line.starts_with(' ') {
            is_kept = SHAPES_THE_AGENT_SESSION.contains(&line);
        }
        if is_kept {
            kept.push_str(line);
            kept.push('\n');
        }
    }
    kept
}

#[test]
fn two_arms_of_one_group_start_with_the_same_bytes_on_each_shipped_profile() {
    for shipped in SHIPPED_PROFILES {
        let profile = what_shapes_the_agent_session(shipped);
        let started = start_a_loop(&["ana", "ben"], TAKES_A_SYSTEM_PROMPT, ONE_TURN, &profile);

        let prompts = started.until_asked("session/prompt", 2);
        let opened = started.until_asked("session/new", 2);

        assert_eq!(opened[0]["systemPrompt"], opened[1]["systemPrompt"]);
        assert_eq!(opened[0]["_meta"], opened[1]["_meta"]);
        assert!(system_prompt_of(&opened[0]).contains(HANDOFF_RULE));
        assert_eq!(above_the_role(&prompts[0]), above_the_role(&prompts[1]));
        assert_ne!(prompt_of(&prompts[0]), prompt_of(&prompts[1]));
        for prompt in &prompts {
            assert!(!prompt_of(prompt).contains(HANDOFF_RULE));
        }
    }
}

#[test]
fn an_agent_with_no_system_prompt_gets_the_rules_first_in_its_prompt() {
    let started = start_a_loop(&["ana", "ben"], TAKES_NO_SYSTEM_PROMPT, ONE_TURN, "");

    let prompts = started.until_asked("session/prompt", 2);

    let opened = started.until_asked("session/new", 2);
    assert!(opened[0].get("systemPrompt").is_none());
    assert_eq!(above_the_role(&prompts[0]), above_the_role(&prompts[1]));
    assert!(above_the_role(&prompts[0]).contains(HANDOFF_RULE));
}

#[test]
fn an_arm_that_comes_back_gets_the_same_system_prompt() {
    let started = start_a_loop(&["ana"], TAKES_A_SYSTEM_PROMPT, RATE_LIMITED, "");
    let first = started.until_asked("session/prompt", 1).remove(0);
    let opened = started.until_asked("session/new", 1).remove(0);
    let _: ArmPaused = started.arms.next_of(method::ARM_PAUSED, &started.first);

    let again = started.restart(LOADS);

    let loaded = again.until_asked("session/load", 1).remove(0);
    let sent = again.until_asked("session/prompt", 2).remove(1);
    assert_eq!(system_prompt_of(&loaded), system_prompt_of(&opened));
    assert_eq!(prompt_of(&sent), prompt_of(&first));
}
