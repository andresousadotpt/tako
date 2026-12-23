use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{Value, json};
use tako_integration::TestTakod;
use tako_integration::arms::{Arms, FakeAgent, params, rpc_error, write_agents};
use tako_integration::git::repo_with_readme;
use tako_integration::remote_mcp::{RelayRun, TestServer};
use tako_platform::secrets::SecretStore;
use tako_protocol::arm::ArmTurnEnded;
use tako_protocol::mcp_server::{
    DeliveryState, McpScope, McpServerAddParams, McpServerList, McpServerRemoveParams,
};
use tako_protocol::storage::FileError;
use tako_protocol::trust::{RepoTrustNotice, TrustState};
use tako_protocol::{code, method};
use tako_testkit::{MemorySecretStore, TempHome, sample};

const IGNORED_LINK: &str = "This link points outside the repo. tako ignores it.";
const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");
const SKIPS_REPO_CONFIG: &str = "untrusted: { meta: { fake.trustWorkspace: false } }\n";
const TAKO_CLI: &str = env!("CARGO_BIN_EXE_tako-cli");
const TAKES_HTTP: &str = "{ agentCapabilities: { mcpCapabilities: { http: true } } }";
const TAKES_NO_HTTP: &str = "{ agentCapabilities: { mcpCapabilities: {} } }";
const LINEAR_URL: &str = "https://mcp.linear.app/mcp";
const KEYCHAIN_HEADER: &str = "Bearer ${keychain:linear-token}";

struct Setup {
    arms: Arms,
    repo: tempfile::TempDir,
    store: Arc<MemorySecretStore>,
    log: PathBuf,
    user_home: tempfile::TempDir,
}

fn script(log: &Path, initialize_reply: &str) -> String {
    format!(
        "log: {}\nsteps:\n    - expect:\n          method: initialize\n          reply: {initialize_reply}\n    - expect: session/new\n    - expect: session/prompt\n    - end_turn\n",
        serde_json::to_string(&log.display().to_string()).unwrap()
    )
}

fn servers_file(servers: Value) -> String {
    json!({ "mcpServers": servers }).to_string()
}

fn write_repo_servers(repo: &Path, servers: Value) {
    let folder = repo.join(".agents");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("mcp.json"), servers_file(servers)).unwrap();
}

fn executable(folder: &Path, name: &str, text: &str) -> PathBuf {
    let path = folder.join(name);
    fs::write(&path, text).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    path
}

fn start(global: Value, repo_servers: Option<Value>, extra: &str) -> Setup {
    start_with_reply(global, repo_servers, extra, TAKES_HTTP)
}

fn start_with_reply(
    global: Value,
    repo_servers: Option<Value>,
    extra: &str,
    initialize_reply: &str,
) -> Setup {
    let home = Arc::new(TempHome::new());
    let log = home.path().join("requests.jsonl");
    let script = script(&log, initialize_reply);
    let agent = FakeAgent {
        name: "fake",
        script: &script,
        extra: &format!("{SKIPS_REPO_CONFIG}{extra}"),
    };
    write_agents(home.path(), Path::new(FAKE_AGENT), &[agent]);
    fs::write(home.path().join("mcp.json"), servers_file(global)).unwrap();
    let repo = repo_with_readme("# api\n");
    if let Some(servers) = repo_servers {
        write_repo_servers(repo.path(), servers);
    }
    let store = Arc::new(MemorySecretStore::new());
    store.set("linear-token", "lin_123").unwrap();
    let user_home = tempfile::tempdir().unwrap();
    let shared = Arc::clone(&store);
    let agent_home = user_home.path().to_path_buf();
    let takod = TestTakod::start_shared(home, move |config| {
        config.shipped_agents = Vec::new();
        config.secrets = shared;
        config.agent_env.user_home = Some(agent_home);
        config.tako_cli = PathBuf::from(TAKO_CLI);
    });
    let arms = Arms::open(takod, &[repo.path()]);
    Setup {
        arms,
        repo,
        store,
        log,
        user_home,
    }
}

fn stdio(command: &str, args: &[&str]) -> Value {
    json!({ "command": command, "args": args })
}

impl Setup {
    fn folder(&self) -> &Path {
        self.repo.path()
    }

    fn global_file(&self) -> PathBuf {
        self.arms.takod.home().join("mcp.json")
    }

    fn servers_of_next_arm(&self) -> Vec<Value> {
        let arm = self.arms.start("fake", "Fix the bug");
        let _: ArmTurnEnded = self.arms.next_of(method::ARM_TURN_ENDED, &arm);
        let request = fs::read_to_string(&self.log)
            .unwrap()
            .lines()
            .rev()
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
            .find(|request| request["method"] == "session/new")
            .expect("the fake agent got no session/new");
        request["params"]["mcpServers"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|server| server["name"] != "tako")
            .cloned()
            .collect()
    }

    fn trust(&self) {
        let report = self.arms.app.get_repo_trust(self.folder()).unwrap();
        self.arms
            .app
            .set_repo_trust(self.folder(), &report.digest)
            .unwrap();
        let folder = self.folder().to_path_buf();
        let notification = self.arms.next_where(|notification| {
            notification.method == method::REPO_TRUST_CHANGED
                && params::<RepoTrustNotice>(notification).folder == folder
                && params::<RepoTrustNotice>(notification).state == TrustState::Trusted
        });
        assert_eq!(
            params::<RepoTrustNotice>(&notification).state,
            TrustState::Trusted
        );
    }

    fn add(&self, name: &str, server: Value) -> Result<(), tako_protocol::CallError> {
        let params = McpServerAddParams {
            scope: McpScope::Global,
            folder: None,
            name: name.to_string(),
            server,
        };
        self.arms.app.add_mcp_server(&params).map(|_| ())
    }

    fn global_text(&self) -> String {
        fs::read_to_string(self.global_file()).unwrap()
    }
}

fn names(servers: &[Value]) -> Vec<(&str, Value)> {
    servers
        .iter()
        .map(|server| (server["name"].as_str().unwrap(), server["args"].clone()))
        .collect()
}

#[test]
fn global_and_trusted_repo_servers_merge_and_your_global_server_wins() {
    let command = FAKE_AGENT;
    let setup = start(
        json!({ "docs": stdio(command, &["global"]) }),
        Some(json!({
            "docs": stdio(command, &["repo"]),
            "api": stdio(command, &["api"])
        })),
        "",
    );
    assert_eq!(
        names(&setup.servers_of_next_arm()),
        [("docs", json!(["global"]))]
    );
    setup.trust();
    assert_eq!(
        names(&setup.servers_of_next_arm()),
        [("docs", json!(["global"])), ("api", json!(["api"]))]
    );
    let list = setup
        .arms
        .app
        .list_mcp_servers(Some(&setup.arms.session))
        .unwrap();
    let clash = list
        .servers
        .iter()
        .find(|row| row.scope == McpScope::Repo && row.name == "docs")
        .unwrap();
    assert_eq!(
        clash.error.as_deref(),
        Some("Your global server `docs` has the same name.")
    );
}

#[test]
fn a_keychain_value_is_filled_from_the_global_file_but_refused_from_a_repo_file() {
    let header = json!({ "Authorization": KEYCHAIN_HEADER });
    let setup = start(
        json!({ "linear": { "url": LINEAR_URL, "headers": header } }),
        Some(json!({ "repo-linear": { "url": LINEAR_URL, "headers": header } })),
        "",
    );
    setup.trust();
    let servers = setup.servers_of_next_arm();
    assert_eq!(servers.len(), 1);
    assert_eq!(servers[0]["name"], "linear");
    assert_eq!(
        servers[0]["headers"],
        json!([{ "name": "Authorization", "value": "Bearer lin_123" }])
    );
    let list = setup
        .arms
        .app
        .list_mcp_servers(Some(&setup.arms.session))
        .unwrap();
    let refused = list
        .servers
        .iter()
        .find(|row| row.name == "repo-linear")
        .unwrap();
    assert_eq!(refused.agents[0].state, DeliveryState::LeftOut);
    assert!(
        refused.agents[0]
            .reason
            .as_deref()
            .unwrap()
            .starts_with("Repo files can't use Keychain values.")
    );
}

fn sse_server(url: &str) -> Value {
    json!({ "type": "sse", "url": url, "headers": { "Authorization": "Bearer ${keychain:sentry-token}" } })
}

fn row_of_fake(setup: &Setup) -> tako_protocol::mcp_server::AgentDelivery {
    let list = setup.arms.app.list_mcp_servers(None).unwrap();
    let row = &list.servers[0];
    assert_eq!(row.agents[0].agent, "fake");
    row.agents[0].clone()
}

#[test]
fn an_sse_server_reaches_an_agent_without_sse_through_the_mcp_relay() {
    let server = TestServer::sse();
    let setup = start(json!({ "sentry": sse_server(&server.url) }), None, "");
    setup.store.set("sentry-token", "tok").unwrap();
    let servers = setup.servers_of_next_arm();
    assert_eq!(servers[0]["command"], TAKO_CLI);
    assert_eq!(servers[0]["args"], json!(["mcp", "relay", server.url]));
    let mut relay = RelayRun::from_entry(&servers[0]);
    relay.send(&json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }));
    assert_eq!(relay.next_message()["result"]["echo"], "tools/list");
    assert!(relay.finish().status.success());
    let row = row_of_fake(&setup);
    assert_eq!(row.state, DeliveryState::Relayed);
    assert_eq!(
        row.reason.as_deref(),
        Some("Through the MCP relay: fake doesn't take sse servers.")
    );
}

#[test]
fn an_http_server_reaches_an_agent_without_http_through_the_mcp_relay() {
    let setup = start_with_reply(
        json!({ "linear": { "url": LINEAR_URL, "headers": { "Authorization": KEYCHAIN_HEADER } } }),
        None,
        "",
        TAKES_NO_HTTP,
    );
    let servers = setup.servers_of_next_arm();
    assert_eq!(servers[0]["command"], TAKO_CLI);
    assert_eq!(
        servers[0]["args"],
        json!(["mcp", "relay", "--http", LINEAR_URL])
    );
    assert_eq!(
        servers[0]["env"][0],
        json!({ "name": "TAKO_MCP_HEADERS", "value": "{\"Authorization\":\"Bearer lin_123\"}" })
    );
    assert_eq!(row_of_fake(&setup).state, DeliveryState::Relayed);
}

#[test]
fn a_relayed_server_that_needs_sign_in_says_so_on_its_row() {
    let server = TestServer::always_unauthorized();
    let setup = start(
        json!({ "sentry": { "type": "sse", "url": server.url } }),
        None,
        "",
    );
    let servers = setup.servers_of_next_arm();
    let end = RelayRun::from_entry(&servers[0]).wait_for_exit();
    assert!(!end.status.success());
    assert!(end.errors.contains("Needs sign-in"), "{}", end.errors);
    let row = row_of_fake(&setup);
    assert_eq!(row.state, DeliveryState::Relayed);
    assert_eq!(
        row.reason.as_deref(),
        Some("Needs sign-in. fake can reach it only with a token in its headers.")
    );
    setup.servers_of_next_arm();
    assert_eq!(
        row_of_fake(&setup).reason.as_deref(),
        Some("Through the MCP relay: fake doesn't take sse servers.")
    );
}

#[test]
fn an_agent_that_never_started_is_unchecked() {
    let setup = start(json!({ "linear": { "url": LINEAR_URL } }), None, "");
    let list = setup.arms.app.list_mcp_servers(None).unwrap();
    assert_eq!(list.servers[0].agents[0].state, DeliveryState::Unchecked);
}

#[test]
fn the_add_flow_keeps_only_the_keychain_name_in_the_file() {
    let setup = start(json!({}), None, "");
    let token = sample::github_token();
    assert!(
        !setup
            .arms
            .app
            .check_secret("linear-token-2")
            .unwrap()
            .exists
    );
    setup.arms.app.set_secret("linear-token-2", &token).unwrap();
    let server = json!({ "url": LINEAR_URL, "headers": { "Authorization": "Bearer ${keychain:linear-token-2}" } });
    setup.add("linear", server).unwrap();
    let text = setup.global_text();
    assert!(text.contains("${keychain:linear-token-2}"), "{text}");
    assert!(!text.contains(&token));
    setup.arms.next_where(|notification| {
        notification.method == method::MCP_SERVER_CHANGED
            && params::<McpServerList>(notification)
                .servers
                .iter()
                .any(|row| row.name == "linear")
    });
}

#[test]
fn a_failed_add_rolls_back_the_secret_it_set() {
    let setup = start(json!({ "linear": { "url": LINEAR_URL } }), None, "");
    setup
        .arms
        .app
        .set_secret("linear-token-2", &sample::github_token())
        .unwrap();
    let server = json!({ "url": LINEAR_URL, "headers": { "Authorization": "Bearer ${keychain:linear-token-2}" } });
    let refused = rpc_error(setup.add("linear", server));
    assert_eq!(refused.code, code::NAME_TAKEN);
    setup.arms.app.delete_secret("linear-token-2").unwrap();
    assert!(
        !setup
            .arms
            .app
            .check_secret("linear-token-2")
            .unwrap()
            .exists
    );
    assert!(!setup.store.contains("linear-token-2").unwrap());
}

#[test]
fn a_repo_server_cant_hold_a_keychain_value() {
    let setup = start(json!({}), None, "");
    let params = McpServerAddParams {
        scope: McpScope::Repo,
        folder: Some(setup.folder().to_path_buf()),
        name: "linear".to_string(),
        server: json!({ "url": LINEAR_URL, "headers": { "Authorization": KEYCHAIN_HEADER } }),
    };
    let refused = rpc_error(setup.arms.app.add_mcp_server(&params));
    assert_eq!(refused.code, code::INVALID_PARAMS);
    assert!(!setup.folder().join(".agents/mcp.json").exists());
}

fn move_out_of_the_repo(setup: &Setup, moved: &str) -> tempfile::TempDir {
    let outside = tempfile::tempdir().unwrap();
    let (from, to) = (setup.folder().join(moved), outside.path().join("moved"));
    fs::rename(&from, &to).unwrap();
    std::os::unix::fs::symlink(&to, &from).unwrap();
    outside
}

fn tako_ignores_repo_servers_behind_a_link(moved: &str) {
    let servers = json!({ "api": stdio(FAKE_AGENT, &["api"]) });
    let setup = start(json!({}), Some(servers), "");
    let outside = move_out_of_the_repo(&setup, moved);
    setup.trust();
    assert!(setup.servers_of_next_arm().is_empty());
    let app = &setup.arms.app;
    let list = app.list_mcp_servers(Some(&setup.arms.session)).unwrap();
    assert!(list.servers.iter().all(|row| row.scope != McpScope::Repo));
    assert_eq!(list.broken[0].message, IGNORED_LINK);

    let refused = rpc_error(app.add_mcp_server(&McpServerAddParams {
        scope: McpScope::Repo,
        folder: Some(setup.folder().to_path_buf()),
        name: "docs".to_string(),
        server: stdio(FAKE_AGENT, &["docs"]),
    }));
    assert_eq!(refused.code, code::MCP_FILE_BROKEN);
    let why: FileError = refused.data_as().unwrap();
    assert_eq!(why.message, IGNORED_LINK);
    assert!(outside.path().join("moved").exists());
    assert!(setup.folder().join(moved).is_symlink());
    assert!(
        !fs::read_to_string(setup.folder().join(".agents/mcp.json"))
            .unwrap()
            .contains("docs")
    );
}

#[test]
fn tako_ignores_a_server_list_that_links_out_of_the_repo() {
    tako_ignores_repo_servers_behind_a_link(".agents/mcp.json");
}

#[test]
fn tako_ignores_a_server_list_in_a_folder_that_links_out_of_the_repo() {
    tako_ignores_repo_servers_behind_a_link(".agents");
}

#[test]
fn remove_takes_a_server_out_and_a_broken_file_is_refused() {
    let setup = start(json!({ "linear": { "url": LINEAR_URL } }), None, "");
    let remove = McpServerRemoveParams {
        scope: McpScope::Global,
        folder: None,
        name: "linear".to_string(),
    };
    setup.arms.app.remove_mcp_server(&remove).unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&setup.global_text()).unwrap(),
        json!({ "mcpServers": {} })
    );
    let missing = rpc_error(setup.arms.app.remove_mcp_server(&remove));
    assert_eq!(missing.code, code::NOT_FOUND);
    fs::write(setup.global_file(), "{\n  \"mcpServers\": {,\n").unwrap();
    let broken = rpc_error(setup.add("docs", stdio(FAKE_AGENT, &[])));
    assert_eq!(broken.code, code::MCP_FILE_BROKEN);
}

#[test]
fn add_to_an_agent_runs_its_mcp_add_and_refuses_a_keychain_value() {
    let bin = tempfile::tempdir().unwrap();
    let out = bin.path().join("added.txt");
    let agent_cli = executable(
        bin.path(),
        "agent-cli",
        &format!("#!/bin/sh\nprintf '%s\\n' \"$@\" > {}\n", out.display()),
    );
    let extra = format!(
        "mcp_add: {cli} mcp add {{name}} -- {{command}}\nmcp_add_http: {cli} mcp add {{name}} --url {{url}}\n",
        cli = agent_cli.display()
    );
    let setup = start(
        json!({
            "postgres": stdio("postgres-mcp", &["--read-only"]),
            "linear": { "url": LINEAR_URL, "headers": { "Authorization": KEYCHAIN_HEADER } }
        }),
        None,
        &extra,
    );
    setup
        .arms
        .app
        .add_mcp_server_to_agent("postgres", "fake")
        .unwrap();
    assert_eq!(
        fs::read_to_string(&out).unwrap(),
        "mcp\nadd\npostgres\n--\npostgres-mcp\n--read-only\n"
    );
    fs::remove_file(&out).unwrap();
    let refused = rpc_error(setup.arms.app.add_mcp_server_to_agent("linear", "fake"));
    assert_eq!(refused.code, code::CANT_ADD);
    assert!(refused.message.contains("Keychain value"));
    assert!(!out.exists());
}

#[test]
fn copy_to_tako_moves_a_found_token_to_the_keychain() {
    let extra = "mcp_config:\n    - { path: ~/agent.json, format: json, pointer: /mcpServers }\n";
    let setup = start(json!({}), None, extra);
    let token = sample::github_token();
    let found = json!({ "mcpServers": { "github": { "type": "http", "url": "https://api.example.com/mcp", "headers": { "Authorization": token } } } });
    fs::write(setup.user_home.path().join("agent.json"), found.to_string()).unwrap();
    let list = setup.arms.app.list_mcp_servers(None).unwrap();
    assert_eq!(list.found[0].name, "github");
    assert!(!list.found[0].clash);
    setup.arms.app.copy_mcp_server("fake", "github").unwrap();
    let text = setup.global_text();
    assert!(text.contains("${keychain:github-authorization}"), "{text}");
    assert!(!text.contains(&token));
    assert!(setup.store.contains("github-authorization").unwrap());
    let again = rpc_error(setup.arms.app.copy_mcp_server("fake", "github"));
    assert_eq!(again.code, code::NAME_TAKEN);
}
