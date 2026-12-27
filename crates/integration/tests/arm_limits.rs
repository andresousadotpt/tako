use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{Value, json};
use tako_integration::TestTakod;
use tako_integration::arms::{Arms, FakeAgent, rpc_error, script_path, write_agents};
use tako_integration::git::repo_with_readme;
use tako_protocol::agent::PermissionMode;
use tako_protocol::arm::{ArmId, ArmStartParams, ArmTurnEnded};
use tako_protocol::mode::ModeOutcome;
use tako_protocol::{code, method};
use tako_testkit::TempHome;

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");
const HIDES_TOOLS: &str = "requests:\n    command: [/rawInput/command]\ndeny:\n    pass: { meta: fake.denied }\n    tools:\n        run: [Shell, Monitor]\n        edit: [Edit, Write]\nwithout_mcp: { meta: { fake.onlyTakosServers: true } }\n";
const HAS_ONLY_MODES: &str = "modes:\n    option: mode\n    read_only: { value: plan }\n    full_access: { value: bypassPermissions }\n";
const TAKES_HTTP: &str = "    - expect:\n          method: initialize\n          reply: { agentCapabilities: { mcpCapabilities: { http: true } } }\n";
const LOADS: &str = "    - expect:\n          method: initialize\n          reply: { agentCapabilities: { loadSession: true, mcpCapabilities: { http: true } } }\n";
const ONE_TURN: &str = "    - expect: session/prompt\n    - end_turn\n";

struct Setup {
    arms: Arms,
    home: Arc<TempHome>,
    log: PathBuf,
    repo: tempfile::TempDir,
}

fn script(log: &Path, steps: &str) -> String {
    format!("log: {}\nsteps:\n{steps}", json!(log.display().to_string()))
}

fn start(steps: &str, profile: &str) -> Setup {
    let home = Arc::new(TempHome::new());
    let log = home.path().join("requests.jsonl");
    let script = script(&log, steps);
    let agent = FakeAgent {
        name: "fake",
        script: &script,
        extra: profile,
    };
    write_agents(home.path(), Path::new(FAKE_AGENT), &[agent]);
    let linear = json!({ "mcpServers": { "linear": { "url": "https://mcp.example.com/mcp" } } });
    fs::write(home.path().join("mcp.json"), linear.to_string()).unwrap();
    let repo = repo_with_readme("# api\n");
    Setup {
        arms: open(&home, repo.path()),
        home,
        log,
        repo,
    }
}

fn open(home: &Arc<TempHome>, repo: &Path) -> Arms {
    let takod = TestTakod::start_shared(Arc::clone(home), |config| {
        config.shipped_agents = Vec::new();
    });
    Arms::open(takod, &[repo])
}

impl Setup {
    fn restart_with(self, steps: &str) -> Setup {
        let Setup {
            arms,
            home,
            log,
            repo,
        } = self;
        drop(arms);
        fs::write(script_path(home.path(), "fake"), script(&log, steps)).unwrap();
        Setup {
            arms: open(&home, repo.path()),
            home,
            log,
            repo,
        }
    }

    fn params(&self, arm_file: &str) -> ArmStartParams {
        ArmStartParams {
            arm_file: Some(arm_file.to_string()),
            open_file: None,
            ..self.arms.params(None, "fake", "Look")
        }
    }

    fn start_arm(&self, arm_file: &str) -> ArmId {
        let arm = self.arms.app.start_arm(&self.params(arm_file)).unwrap().arm;
        self.arms
            .next_of::<ArmTurnEnded>(method::ARM_TURN_ENDED, &arm);
        arm
    }

    fn requests(&self, method: &str) -> Vec<Value> {
        fs::read_to_string(&self.log)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
            .filter(|request| request["method"] == method)
            .map(|request| request["params"].clone())
            .collect()
    }
}

fn server_names(params: &Value) -> Vec<&str> {
    let servers = params["mcpServers"].as_array().unwrap();
    servers
        .iter()
        .map(|server| server["name"].as_str().unwrap())
        .collect()
}

fn mode_handshake(value: &str) -> String {
    format!(
        "    - expect: initialize\n    - expect:\n          method: session/new\n          reply:\n              configOptions:\n                  - {{ id: mode, name: Mode, type: select, currentValue: plan, options: [{{ value: plan, name: Plan }}, {{ value: bypassPermissions, name: Full }}] }}\n    - expect:\n          method: session/set_config_option\n          params: {{ configId: mode, value: {value} }}\n"
    )
}

#[test]
fn an_arm_that_only_reads_gets_no_other_tool_and_no_server_of_yours() {
    let refused = "    - ask_permission:\n          tool_call: { toolCallId: run, title: Run, kind: execute, rawInput: { command: ls } }\n          expect: reject_once\n";
    let steps = format!(
        "{TAKES_HTTP}    - expect: session/new\n    - expect: session/prompt\n{refused}    - end_turn\n"
    );
    let setup = start(&steps, HIDES_TOOLS);
    setup.start_arm("reviewer");
    let meta = &setup.requests("session/new")[0]["_meta"]["fake"];
    assert_eq!(meta["denied"], json!(["Shell", "Monitor", "Edit", "Write"]));
    assert_eq!(meta["onlyTakosServers"], json!(true));
    assert_eq!(server_names(&setup.requests("session/new")[0]), ["tako"]);
}

#[test]
fn an_arm_with_every_tool_keeps_your_servers() {
    let steps = format!("{TAKES_HTTP}    - expect: session/new\n{ONE_TURN}");
    let setup = start(&steps, HIDES_TOOLS);
    setup.start_arm("writer");
    let meta = &setup.requests("session/new")[0]["_meta"];
    assert_eq!(meta["fake"]["denied"], Value::Null);
    assert_eq!(meta["fake"]["onlyTakosServers"], Value::Null);
    assert_eq!(
        server_names(&setup.requests("session/new")[0]),
        ["tako", "linear"]
    );
}

#[test]
fn an_arm_that_cant_edit_stays_in_read_only_on_an_agent_that_cant_hide_tools() {
    let steps = format!("{}{ONE_TURN}", mode_handshake("plan"));
    let setup = start(&steps, HAS_ONLY_MODES);
    setup.start_arm("reviewer");
    let app = &setup.arms.app;
    let answer = app
        .set_session_mode(&setup.arms.session, PermissionMode::FullAccess)
        .unwrap();
    assert_eq!(answer.arms[0].outcome, ModeOutcome::Set);
    assert_eq!(setup.requests("session/set_config_option").len(), 1);
}

#[test]
fn a_restart_keeps_the_limits() {
    let setup = start(
        &format!("{LOADS}    - expect: session/new\n{ONE_TURN}"),
        HIDES_TOOLS,
    );
    let arm = setup.start_arm("reviewer");
    let setup = setup.restart_with(&format!("{LOADS}    - expect: session/load\n{ONE_TURN}"));
    setup.arms.app.prompt_arm(&arm, "Go on").unwrap();
    setup
        .arms
        .next_of::<ArmTurnEnded>(method::ARM_TURN_ENDED, &arm);
    let loaded = &setup.requests("session/load")[0];
    assert_eq!(
        loaded["_meta"]["fake"]["denied"],
        json!(["Shell", "Monitor", "Edit", "Write"])
    );
    assert_eq!(server_names(loaded), ["tako"]);
}

#[test]
fn an_arm_file_that_isnt_there_starts_nothing() {
    let setup = start(ONE_TURN, HIDES_TOOLS);
    let error = rpc_error(setup.arms.app.start_arm(&setup.params("reveiwer")));
    assert_eq!(error.code, code::NOT_FOUND);
    assert!(error.message.contains("reveiwer"), "{}", error.message);
}
