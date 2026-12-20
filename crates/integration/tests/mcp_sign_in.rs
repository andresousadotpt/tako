use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;

use serde_json::{Value, json};
use tako_integration::TestTakod;
use tako_integration::arms::{Arms, FakeAgent, params, rpc_error, write_agents};
use tako_integration::git::repo_with_readme;
use tako_protocol::arm::ArmTurnEnded;
use tako_protocol::mcp_server::{
    CantSignInData, ServerSignIn, SignInAnswer, SignInAsked, SignInState, SignedIn,
};
use tako_protocol::types::ClientKind;
use tako_protocol::{code, method};
use tako_testkit::TempHome;

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");
const LINK: &str = "https://auth.example.com/authorize?state=abc";
const MESSAGE: &str = "Authenticate with MCP server linear";
const RECONNECT: &str = "mcp_reconnect: /mcp reconnect\n";

struct Setup {
    arms: Arms,
    log: PathBuf,
    _repo: tempfile::TempDir,
}

fn elicit(url: &str, answer: &str) -> String {
    format!(
        "    - elicit_url: {{ url: {}, message: {MESSAGE}, expect: {answer} }}\n",
        serde_json::to_string(url).unwrap()
    )
}

fn arm_script(log: &Path, url: &str, answer: &str) -> String {
    format!(
        "log: {}\nsteps:\n    - expect: initialize\n    - expect: session/new\n    - expect: session/prompt\n{}    - end_turn\n",
        quoted(log),
        elicit(url, answer)
    )
}

fn quoted(path: &Path) -> String {
    serde_json::to_string(&path.display().to_string()).unwrap()
}

fn start(script: impl FnOnce(&Path) -> String, extra: &str) -> Setup {
    let home = Arc::new(TempHome::new());
    let log = home.path().join("requests.jsonl");
    let script = script(&log);
    let agent = FakeAgent {
        name: "fake",
        script: &script,
        extra,
    };
    write_agents(home.path(), Path::new(FAKE_AGENT), &[agent]);
    let servers =
        json!({ "mcpServers": { "linear": { "url": "https://linear.example.com/mcp" } } });
    fs::write(home.path().join("mcp.json"), servers.to_string()).unwrap();
    let repo = repo_with_readme("# api\n");
    let takod = TestTakod::start_shared(home, |config| {
        config.shipped_agents = Vec::new();
    });
    let arms = Arms::open(takod, &[repo.path()]);
    Setup {
        arms,
        log,
        _repo: repo,
    }
}

impl Setup {
    fn asked(&self) -> SignInAsked {
        params(&self.arms.next(method::MCP_SERVER_SIGN_IN_ASKED))
    }

    fn linear_sign_ins(&self) -> Vec<ServerSignIn> {
        let list = self.arms.app.list_mcp_servers(None).unwrap();
        let row = list
            .servers
            .into_iter()
            .find(|row| row.name == "linear")
            .unwrap();
        row.sign_in
    }

    fn requests(&self) -> Vec<Value> {
        fs::read_to_string(&self.log)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }
}

#[test]
fn accept_answers_the_agent_and_returns_the_link() {
    let setup = start(|log| arm_script(log, LINK, "accept"), "");
    let arm = setup.arms.start("fake", "Fix the bug");
    let asked = setup.asked();
    assert_eq!(asked.arm.as_ref(), Some(&arm));
    assert_eq!(asked.agent, "fake");
    assert_eq!(asked.server.as_deref(), Some("linear"));
    assert_eq!(asked.host, "auth.example.com");
    assert_eq!(asked.reason, None);
    assert_eq!(setup.linear_sign_ins()[0].state, SignInState::Asked);
    let answered = setup
        .arms
        .app
        .answer_mcp_sign_in(&asked.sign_in, SignInAnswer::Accept)
        .unwrap();
    assert_eq!(answered.url.as_deref(), Some(LINK));
    let signed_in: SignedIn = params(&setup.arms.next(method::MCP_SERVER_SIGNED_IN));
    assert_eq!(signed_in.sign_in, asked.sign_in);
    assert_eq!(signed_in.server.as_deref(), Some("linear"));
    let ended: ArmTurnEnded = setup.arms.next_of(method::ARM_TURN_ENDED, &arm);
    assert_eq!(ended.stop_reason, "end_turn");
    assert_eq!(setup.linear_sign_ins()[0].state, SignInState::SignedIn);
}

#[test]
fn not_now_declines() {
    let setup = start(|log| arm_script(log, LINK, "decline"), "");
    let arm = setup.arms.start("fake", "Fix the bug");
    let asked = setup.asked();
    let answered = setup
        .arms
        .app
        .answer_mcp_sign_in(&asked.sign_in, SignInAnswer::Decline)
        .unwrap();
    assert_eq!(answered.url, None);
    let ended: ArmTurnEnded = setup.arms.next_of(method::ARM_TURN_ENDED, &arm);
    assert_eq!(ended.stop_reason, "end_turn");
    assert!(setup.linear_sign_ins().is_empty());
}

#[test]
fn a_link_that_isnt_https_cant_be_accepted() {
    let link = "http://auth.example.com/authorize";
    let setup = start(|log| arm_script(log, link, "decline"), "");
    let arm = setup.arms.start("fake", "Fix the bug");
    let asked = setup.asked();
    assert_eq!(asked.reason.as_deref(), Some("tako opens only https links"));
    let error = rpc_error(
        setup
            .arms
            .app
            .answer_mcp_sign_in(&asked.sign_in, SignInAnswer::Accept),
    );
    assert_eq!(error.code, code::INVALID_PARAMS);
    setup
        .arms
        .app
        .answer_mcp_sign_in(&asked.sign_in, SignInAnswer::Decline)
        .unwrap();
    let ended: ArmTurnEnded = setup.arms.next_of(method::ARM_TURN_ENDED, &arm);
    assert_eq!(ended.stop_reason, "end_turn");
}

fn reconnect_script(log: &Path) -> String {
    format!(
        "log: {}\nsteps:\n    - expect: initialize\n    - expect: session/new\n    - expect:\n          method: session/prompt\n          params: {{ prompt: [{{ type: text, text: /mcp reconnect }}] }}\n{}    - end_turn\n",
        quoted(log),
        elicit(LINK, "accept")
    )
}

#[test]
fn reconnect_sends_the_profiles_prompt_in_a_short_agent_session() {
    let setup = start(reconnect_script, RECONNECT);
    let app = setup.arms.takod.connect_as(ClientKind::Test);
    let reconnecting = thread::spawn(move || app.reconnect_mcp_servers("fake"));
    let asked = setup.asked();
    assert_eq!(asked.arm, None);
    assert_eq!(asked.server.as_deref(), Some("linear"));
    setup
        .arms
        .app
        .answer_mcp_sign_in(&asked.sign_in, SignInAnswer::Accept)
        .unwrap();
    reconnecting.join().unwrap().unwrap();
    let requests = setup.requests();
    let methods: Vec<&str> = requests
        .iter()
        .map(|request| request["method"].as_str().unwrap())
        .collect();
    assert_eq!(methods, ["initialize", "session/new", "session/prompt"]);
    let home = setup.arms.takod.home().display().to_string();
    assert_eq!(requests[1]["params"]["cwd"], home.as_str());
}

#[test]
fn reconnect_without_mcp_reconnect_is_refused() {
    let setup = start(|log| arm_script(log, LINK, "accept"), "");
    let error = rpc_error(setup.arms.app.reconnect_mcp_servers("fake"));
    assert_eq!(error.code, code::CANT_SIGN_IN);
    let data: CantSignInData = error.data_as().unwrap();
    assert_eq!(data.agent, "fake");
}
