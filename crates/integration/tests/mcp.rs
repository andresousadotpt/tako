use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tako_integration::arms::{Arms, FakeAgent, script_path, write_agents};
use tako_integration::git::repo_with_readme;
use tako_integration::remote_mcp::RelayRun;
use tako_integration::{TestTakod, WAIT};
use tako_protocol::arm::{ArmId, ArmPaused, ArmTurnEnded};
use tako_protocol::business_knowledge::KeepRuleParams;
use tako_protocol::learner::LearnerKnowParams;
use tako_protocol::method;
use tako_testkit::TempHome;
use tako_testkit::http::{self, HttpReply};

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");
const TAKO_CLI: &str = env!("CARGO_BIN_EXE_tako-cli");
const POLL: Duration = Duration::from_millis(50);
const OAUTH_NOTE: &str = "# OAuth refresh\n\nRefresh tokens expire after thirty days.\n";
const MCP_VERSION: &str = "2025-11-25";
const TAKES_HTTP_AND_PROMPTS: &str = "{ agentCapabilities: { loadSession: true, mcpCapabilities: { http: true }, sessionCapabilities: { systemPrompt: {} } } }";
const ONE_TURN: &str = "    - expect: session/new\n    - expect: session/prompt\n    - end_turn\n";
const RATE_LIMITED: &str = "    - expect: session/new\n    - expect: session/prompt\n    - error:\n          code: -32003\n          message: Rate limit reached\n          data: { resetsAt: \"2999-01-01T00:00:00Z\" }\n";
const LOADS: &str = "    - expect: session/load\n    - expect: session/prompt\n    - end_turn\n";

struct Running {
    arms: Arms,
    log: PathBuf,
    _repo: tempfile::TempDir,
}

struct TakoEntry {
    url: String,
    token: String,
    system_prompt: Value,
}

fn script(log: &Path, initialize_reply: &str, steps: &str) -> String {
    format!(
        "log: {}\nsteps:\n    - expect:\n          method: initialize\n          reply: {initialize_reply}\n{steps}",
        serde_json::to_string(&log.display().to_string()).unwrap()
    )
}

fn new_home() -> Arc<TempHome> {
    let home = TempHome::new();
    let notes = home.path().join("notes");
    fs::create_dir_all(&notes).unwrap();
    fs::write(notes.join("oauth.md"), OAUTH_NOTE).unwrap();
    Arc::new(home)
}

fn log_path(home: &Path) -> PathBuf {
    home.join("requests.jsonl")
}

fn start_in(home: &Arc<TempHome>, repo: tempfile::TempDir, script_text: &str) -> Running {
    let log = log_path(home.path());
    let agent = FakeAgent {
        name: "fake",
        script: script_text,
        extra: "",
    };
    write_agents(home.path(), Path::new(FAKE_AGENT), &[agent]);
    let takod = TestTakod::start_shared(Arc::clone(home), |config| {
        config.shipped_agents = Vec::new();
        config.tako_cli = PathBuf::from(TAKO_CLI);
    });
    let arms = Arms::open(takod, &[repo.path()]);
    Running {
        arms,
        log,
        _repo: repo,
    }
}

fn start(initialize_reply: &str) -> Running {
    let home = new_home();
    let text = script(&log_path(home.path()), initialize_reply, ONE_TURN);
    start_in(&home, repo_with_readme("# api\n"), &text)
}

impl Running {
    fn run_one_turn(&self) -> ArmId {
        let arm = self.arms.start("fake", "Fix the bug");
        let _: ArmTurnEnded = self.arms.next_of(method::ARM_TURN_ENDED, &arm);
        arm
    }

    fn params_of(&self, wanted: &str) -> Value {
        fs::read_to_string(&self.log)
            .unwrap()
            .lines()
            .rev()
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
            .find(|request| request["method"] == wanted)
            .unwrap_or_else(|| panic!("the fake agent got no {wanted}"))["params"]
            .clone()
    }

    fn tako_entry(&self, wanted: &str) -> TakoEntry {
        let params = self.params_of(wanted);
        let entry = &params["mcpServers"][0];
        assert_eq!(entry["type"], "http");
        assert_eq!(entry["name"], "tako");
        assert_eq!(entry["headers"][0]["name"], "Authorization");
        let bearer = entry["headers"][0]["value"].as_str().unwrap();
        TakoEntry {
            url: entry["url"].as_str().unwrap().to_string(),
            token: bearer.strip_prefix("Bearer ").unwrap().to_string(),
            system_prompt: params["systemPrompt"].clone(),
        }
    }
}

fn prompt_text(entry: &TakoEntry) -> &str {
    entry.system_prompt["content"][0]["text"].as_str().unwrap()
}

fn mcp_call(url: &str, headers: &[(&str, &str)], method: &str, params: Value) -> HttpReply {
    let body = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
    let mut all = vec![
        ("Content-Type", "application/json"),
        ("Accept", "application/json, text/event-stream"),
        ("MCP-Protocol-Version", MCP_VERSION),
    ];
    all.extend_from_slice(headers);
    http::post(url, &all, &body.to_string()).unwrap()
}

fn search(entry: &TakoEntry, query: &str) -> HttpReply {
    let bearer = format!("Bearer {}", entry.token);
    let params = json!({ "name": "search", "arguments": { "query": query } });
    mcp_call(
        &entry.url,
        &[("Authorization", &bearer)],
        "tools/call",
        params,
    )
}

fn read(entry: &TakoEntry, path: &Path) -> HttpReply {
    let bearer = format!("Bearer {}", entry.token);
    let params = json!({ "name": "read", "arguments": { "path": path } });
    mcp_call(
        &entry.url,
        &[("Authorization", &bearer)],
        "tools/call",
        params,
    )
}

fn search_text(reply: &HttpReply) -> String {
    assert_eq!(reply.status, 200, "{}", reply.body);
    let result: Value = serde_json::from_str(&reply.body).unwrap();
    result["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .to_string()
}

fn search_until_found(entry: &TakoEntry, query: &str, wanted: &str) -> String {
    let started = Instant::now();
    loop {
        let text = search_text(&search(entry, query));
        if text.contains(wanted) {
            return text;
        }
        assert!(
            started.elapsed() < WAIT,
            "search never found {wanted:?}. Last: {text}"
        );
        thread::sleep(POLL);
    }
}

#[test]
fn an_arm_gets_takos_server_searches_it_and_loses_it_when_it_stops() {
    let running = start(TAKES_HTTP_AND_PROMPTS);
    let arm = running.run_one_turn();
    let entry = running.tako_entry("session/new");
    assert!(entry.url.starts_with("http://127.0.0.1:"), "{}", entry.url);
    assert_eq!(entry.system_prompt["mode"], "append");
    assert!(prompt_text(&entry).starts_with("tako holds your"));
    let found = search_until_found(&entry, "refresh tokens", "thirty days");
    assert!(found.contains("OAuth refresh"), "{found}");
    running.arms.app.stop_arm(&arm).unwrap();
    assert_eq!(search(&entry, "refresh tokens").status, 401);
}

#[test]
fn an_arm_can_ask_what_you_know() {
    let running = start(TAKES_HTTP_AND_PROMPTS);
    running.run_one_turn();
    let entry = running.tako_entry("session/new");
    let ask = |arguments: Value| {
        let bearer = format!("Bearer {}", entry.token);
        let params = json!({ "name": "learner_get", "arguments": arguments });
        let headers = [("Authorization", bearer.as_str())];
        search_text(&mcp_call(&entry.url, &headers, "tools/call", params))
    };
    let new = "Level 0 of 5: it's new to the user.";
    assert_eq!(ask(json!({ "path": "README.md" })), new);
    assert_eq!(ask(json!({ "concept": "OAuth" })), new);
    let repo = running.arms.app.list_repos().unwrap().repos.remove(0).repo;
    let know = LearnerKnowParams {
        repo,
        path: "README.md".to_string(),
        undo: false,
    };
    running.arms.app.learner_know(&know).unwrap();
    let known = ask(json!({ "path": "." }));
    assert!(known.starts_with("Level 4 of 5"), "{known}");
    assert!(ask(json!({ "path": "../other" })).contains("isn't in your repo"));
    assert!(ask(json!({})).contains("a path or a concept"));
}

#[test]
fn the_system_prompt_has_the_repos_business_knowledge() {
    let home = new_home();
    let text = script(&log_path(home.path()), TAKES_HTTP_AND_PROMPTS, ONE_TURN);
    let running = start_in(&home, repo_with_readme("# api\n"), &text);
    let started = Instant::now();
    let repo = loop {
        let mut repos = running.arms.app.list_repos().unwrap().repos;
        if let Some(listed) = repos.pop() {
            break listed.repo;
        }
        assert!(started.elapsed() < WAIT, "the repo has no ID");
        thread::sleep(POLL);
    };
    let kept = KeepRuleParams {
        session: running.arms.session.clone(),
        repo,
        rule: "Users can have two teams.".to_string(),
    };
    running.arms.app.keep_rule(&kept).unwrap();
    running.run_one_turn();
    let entry = running.tako_entry("session/new");
    assert!(prompt_text(&entry).starts_with("tako holds your"));
    let sent = entry.system_prompt.to_string();
    assert!(sent.contains("Users can have two teams."), "{sent}");
    assert_eq!(
        running.params_of("session/prompt")["prompt"][0]["text"],
        "Fix the bug"
    );
}

#[test]
fn a_plain_search_finds_the_librarys_docs_and_your_notes() {
    let home = new_home();
    let library = repo_with_readme("# Handbook\n\nRefresh tokens rotate at every use.\n");
    let private = library.path().canonicalize().unwrap().join("private.md");
    fs::write(&private, "# Private\n\nThe refresh tokens of the bank.\n").unwrap();
    fs::write(library.path().join("tokens.rs"), "fn refresh_tokens() {}\n").unwrap();
    let settings = format!(
        "knowledge_library: [{}]\npermissions:\n    deny: [\"read({})\"]\n",
        library.path().display(),
        private.display()
    );
    fs::write(home.path().join("settings.yaml"), settings).unwrap();
    let text = script(&log_path(home.path()), TAKES_HTTP_AND_PROMPTS, ONE_TURN);
    let running = start_in(&home, repo_with_readme("# api\n"), &text);
    running.run_one_turn();
    let entry = running.tako_entry("session/new");

    let found = search_until_found(&entry, "refresh tokens", "rotate at every use");
    assert!(found.contains("README.md:1-3 (library)"), "{found}");
    assert!(found.contains("OAuth refresh"), "{found}");
    assert!(!found.contains("bank"), "{found}");
    assert!(!found.contains("tokens.rs"), "{found}");
}

#[test]
fn your_read_rules_count_for_takos_own_tools_too() {
    let home = new_home();
    let notes = home.path().canonicalize().unwrap().join("notes");
    let (private, ask) = (notes.join("private.md"), notes.join("ask.md"));
    for (path, name) in [(&private, "Private"), (&ask, "Ask first")] {
        fs::write(path, format!("# {name}\n\nThe refresh tokens of {name}.\n")).unwrap();
    }
    let rules = format!(
        "permissions:\n    deny: [\"read({})\"]\n    ask: [\"read({})\"]\n",
        private.display(),
        ask.display()
    );
    fs::write(home.path().join("settings.yaml"), rules).unwrap();
    let text = script(&log_path(home.path()), TAKES_HTTP_AND_PROMPTS, ONE_TURN);
    let running = start_in(&home, repo_with_readme("# api\n"), &text);
    running.run_one_turn();
    let entry = running.tako_entry("session/new");

    let found = search_until_found(&entry, "refresh tokens", "OAuth refresh");
    assert!(!found.contains("Private"), "{found}");
    assert!(!found.contains("Ask first"), "{found}");
    let refused = search_text(&read(&entry, &private));
    assert!(refused.contains("keeps you out of this file"), "{refused}");
    let asks = search_text(&read(&entry, &ask));
    assert!(asks.contains("asks the user first"), "{asks}");
    let allowed = search_text(&read(&entry, &notes.join("oauth.md")));
    assert!(allowed.contains("thirty days"), "{allowed}");
}

#[test]
fn initialize_returns_the_same_context_text_as_the_system_prompt() {
    let running = start(TAKES_HTTP_AND_PROMPTS);
    running.run_one_turn();
    let entry = running.tako_entry("session/new");
    let bearer = format!("Bearer {}", entry.token);
    let params = json!({
        "protocolVersion": MCP_VERSION,
        "capabilities": {},
        "clientInfo": { "name": "test", "version": "1.0" }
    });
    let reply = mcp_call(
        &entry.url,
        &[("Authorization", &bearer)],
        "initialize",
        params,
    );
    let result: Value = serde_json::from_str(&reply.body).unwrap();
    assert_eq!(result["result"]["instructions"], prompt_text(&entry));
}

#[test]
fn takos_server_refuses_a_missing_token_an_origin_and_another_host() {
    let running = start(TAKES_HTTP_AND_PROMPTS);
    running.run_one_turn();
    let entry = running.tako_entry("session/new");
    let bearer = format!("Bearer {}", entry.token);
    let no_token = mcp_call(&entry.url, &[], "tools/list", json!({}));
    assert_eq!(no_token.status, 401);
    let with_origin = mcp_call(
        &entry.url,
        &[
            ("Authorization", &bearer),
            ("Origin", "https://example.com"),
        ],
        "tools/list",
        json!({}),
    );
    assert_eq!(with_origin.status, 403);
    let other_host = mcp_call(
        &entry.url,
        &[("Authorization", &bearer), ("Host", "example.com")],
        "tools/list",
        json!({}),
    );
    assert_eq!(other_host.status, 403);
}

#[test]
fn an_agent_without_http_reaches_takos_server_through_the_mcp_relay() {
    let running = start("{ agentCapabilities: { sessionCapabilities: { systemPrompt: {} } } }");
    let arm = running.run_one_turn();
    let params = running.params_of("session/new");
    let entry = &params["mcpServers"][0];
    assert_eq!(entry["name"], "tako");
    assert_eq!(entry["command"], TAKO_CLI);
    assert_eq!(entry["args"][2], "--http");
    assert_eq!(entry["env"][0]["name"], "TAKO_MCP_HEADERS");
    let mut relay = RelayRun::from_entry(entry);
    relay.send(&json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": MCP_VERSION,
            "capabilities": {},
            "clientInfo": { "name": "test", "version": "1.0" }
        }
    }));
    let initialized = relay.next_message();
    assert_eq!(
        initialized["result"]["instructions"],
        params["systemPrompt"]["content"][0]["text"]
    );
    relay.send(&json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {} }));
    let tools = relay.next_message();
    let names: Vec<&str> = tools["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"search"), "{names:?}");
    running.arms.app.stop_arm(&arm).unwrap();
    relay.send(&json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/list", "params": {} }));
    let end = relay.wait_for_exit();
    assert!(!end.status.success());
}

#[test]
fn a_restored_arm_gets_the_saved_context_text_and_a_new_token() {
    let home = new_home();
    let repo = repo_with_readme("# api\n");
    let repo_path = repo.path().to_path_buf();
    let log = log_path(home.path());
    let first = start_in(
        &home,
        repo,
        &script(&log, TAKES_HTTP_AND_PROMPTS, RATE_LIMITED),
    );
    let arm = first.arms.start("fake", "Fix the bug");
    let _: ArmPaused = first.arms.next_of(method::ARM_PAUSED, &arm);
    let before = first.tako_entry("session/new");
    let library = tempfile::Builder::new()
        .prefix("api-docs")
        .tempdir()
        .unwrap();
    let settings = format!("knowledge_library:\n  - {}\n", library.path().display());
    fs::write(home.path().join(takod::SETTINGS_FILE), settings).unwrap();
    let Running { arms, _repo, .. } = first;
    drop(arms);
    let loads = script(&log, TAKES_HTTP_AND_PROMPTS, LOADS);
    fs::write(script_path(home.path(), "fake"), loads).unwrap();
    let takod = TestTakod::start_shared(Arc::clone(&home), |config| {
        config.shipped_agents = Vec::new();
    });
    let second = Running {
        arms: Arms::open(takod, &[&repo_path]),
        log,
        _repo,
    };
    let _: ArmTurnEnded = second.arms.next_of(method::ARM_TURN_ENDED, &arm);
    let after = second.tako_entry("session/load");
    assert_eq!(prompt_text(&after), prompt_text(&before));
    assert!(!prompt_text(&after).contains("api-docs"));
    assert_ne!(after.token, before.token);
    let old_token_on_new_server = TakoEntry {
        url: after.url.clone(),
        token: before.token.clone(),
        system_prompt: Value::Null,
    };
    assert_eq!(search(&old_token_on_new_server, "oauth").status, 401);
    assert_eq!(search(&after, "oauth").status, 200);
}
