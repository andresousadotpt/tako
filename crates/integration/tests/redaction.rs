use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tako_integration::arms::{Arms, FakeAgent, arm_of, params, rpc_error, write_agents};
use tako_integration::git::repo_with_readme;
use tako_integration::{TestTakod, next_notification_named};
use tako_platform::secrets::SecretStore;
use tako_protocol::agent::{Agent, AgentState, PermissionMode};
use tako_protocol::arm::{ArmFailed, ArmId, ArmTurnEnded, ArmUpdate};
use tako_protocol::method;
use tako_protocol::mode::{ArmMode, ModeOutcome};
use tako_protocol::permission::{PermissionAsked, PermissionClosed};
use tako_protocol::types::ClientKind;
use tako_redact::REDACTED;
use tako_testkit::{MemorySecretStore, TempHome, sample};
use takod::agents::installer::NpmInstaller;

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");

fn leaky_script(token: &str, value: &str) -> String {
    format!(
        "steps:\n    - expect: initialize\n    - expect: session/new\n    - expect: session/prompt\n    - text: \"Using {token}\"\n    - send: {{ sessionUpdate: tool_call, toolCallId: run-1, title: \"curl -H {token}\", kind: execute, rawInput: {{ command: \"curl -u {value}\" }} }}\n    - ask_permission:\n          tool_call: {{ toolCallId: run-1, title: \"curl -u {value}\", kind: execute, rawInput: {{ token: \"{token}\" }} }}\n          expect: allow_once\n    - end_turn\n"
    )
}

fn leaky_failure_script(token: &str, value: &str) -> String {
    format!(
        "steps:\n    - expect: initialize\n    - expect:\n          method: session/new\n          params: {{ cwd: \"{token} {value}\" }}\n"
    )
}

fn start_with_secret(script: &str, value: &str) -> (Arms, tempfile::TempDir) {
    start_agent(TempHome::new(), Path::new(FAKE_AGENT), script, "", value)
}

fn start_agent(
    home: TempHome,
    program: &Path,
    script: &str,
    extra: &str,
    value: &str,
) -> (Arms, tempfile::TempDir) {
    let agent = FakeAgent {
        name: "fake",
        script,
        extra,
    };
    write_agents(home.path(), program, &[agent]);
    let store = Arc::new(MemorySecretStore::new());
    store.set("deploy-password", value).unwrap();
    let takod = TestTakod::start_in(home, |config| {
        config.shipped_agents = Vec::new();
        config.secrets = store;
    });
    let repo = repo_with_readme("# api\n");
    (Arms::open(takod, &[repo.path()]), repo)
}

fn next_update(arms: &Arms, arm: &ArmId, kind: &str) -> Value {
    let notification = arms.next_where(|notification| {
        notification.method == method::ARM_UPDATE
            && arm_of(notification) == Some(arm.0.as_str())
            && notification.params.as_ref().unwrap()["update"]["sessionUpdate"] == kind
    });
    params::<ArmUpdate>(&notification).update
}

fn assert_redacted(shown: &Value, token: &str, value: &str) {
    assert_text_redacted(&shown.to_string(), token, value);
}

fn assert_text_redacted(text: &str, token: &str, value: &str) {
    assert!(!text.contains(token), "the token showed in {text}");
    assert!(!text.contains(value), "the stored value showed in {text}");
    assert!(text.contains(REDACTED), "nothing was redacted in {text}");
}

#[test]
fn a_secret_reaches_the_app_redacted() {
    let token = sample::github_token();
    let value = sample::password();
    let (arms, _repo) = start_with_secret(&leaky_script(&token, &value), &value);
    let arm = arms.start("fake", &format!("Deploy it with {value}"));
    let prompt = next_update(&arms, &arm, "user_message_chunk");
    assert_eq!(
        prompt["content"]["text"],
        format!("Deploy it with {REDACTED}")
    );
    let chunk = next_update(&arms, &arm, "agent_message_chunk");
    assert_eq!(chunk["content"]["text"], format!("Using {REDACTED}"));
    let tool_call = next_update(&arms, &arm, "tool_call");
    assert_eq!(tool_call["title"], format!("curl -H {REDACTED}"));
    assert_eq!(
        tool_call["rawInput"]["command"],
        format!("curl -u {REDACTED}")
    );
    let asked: PermissionAsked = arms.next_of(method::PERMISSION_ASKED, &arm);
    assert_redacted(&asked.tool_call, &token, &value);
    assert_eq!(asked.tool_call["title"], format!("curl -u {REDACTED}"));
    let listed = arms
        .app
        .list_permissions(Some(&arms.session))
        .unwrap()
        .permissions;
    assert_eq!(listed, std::slice::from_ref(&asked));
    arms.app
        .answer_permission(&asked.permission, "allow-once")
        .unwrap();
    let _: PermissionClosed = params(&arms.next(method::PERMISSION_CLOSED));
    let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    let history = arms.app.arm_history(&arm).unwrap().updates;
    assert!(history.contains(&prompt), "{history:?}");
    assert!(history.contains(&chunk), "{history:?}");
    assert!(history.contains(&tool_call), "{history:?}");
    for update in &history {
        assert_redacted(update, &token, &value);
    }
}

#[test]
fn a_secret_in_a_failure_reaches_the_app_redacted() {
    let token = sample::github_token();
    let value = sample::password();
    let (arms, _repo) = start_with_secret(&leaky_failure_script(&token, &value), &value);
    let arm = arms.start("fake", "Fix the bug");
    let failed: ArmFailed = arms.next_of(method::ARM_FAILED, &arm);
    for text in [&failed.message, &failed.stderr] {
        assert!(text.contains("Step 2 expects session/new"), "{failed:?}");
        assert_text_redacted(text, &token, &value);
    }
}

const MODES: &str =
    "modes:\n    option: mode\n    ask: { value: read-only }\n    accept_edits: { value: write }\n";
const HANDSHAKE: &str = "steps:\n    - expect: initialize\n    - expect: session/new\n";
const LINES_KEPT: usize = 20;

fn refuses_the_next_mode(turn: &str, token: &str, value: &str) -> String {
    format!(
        "steps:\n    - expect: initialize\n    - expect:\n          method: session/new\n          reply:\n              configOptions:\n                  - {{ id: mode, name: Mode, type: select, currentValue: write, options: [{{ value: read-only, name: Read }}, {{ value: write, name: Write }}] }}\n    - expect: session/set_config_option\n    - expect: session/prompt\n{turn}    - end_turn\n    - expect:\n          method: session/set_config_option\n          params: {{ value: \"{token} {value}\" }}\n"
    )
}

fn start_with_modes(turn: &str, token: &str, value: &str) -> (Arms, tempfile::TempDir) {
    let script = refuses_the_next_mode(turn, token, value);
    let program = Path::new(FAKE_AGENT);
    start_agent(TempHome::new(), program, &script, MODES, value)
}

fn executable(folder: &Path, name: &str, body: &str) -> PathBuf {
    let path = folder.join(name);
    fs::create_dir_all(folder).unwrap();
    fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    path
}

fn secret_of_two_lines() -> (String, String) {
    let last_line = sample::password();
    (format!("first half\n{last_line}"), last_line)
}

fn prints_the_secret_at_the_cut(secret: &str) -> String {
    let after = "line\n".repeat(LINES_KEPT - 1);
    format!("printf '%s\\n%s' '{secret}' '{after}' >&2")
}

#[test]
fn a_secret_in_a_refused_mode_change_reaches_the_app_redacted() {
    let token = sample::github_token();
    let value = sample::password();
    let (arms, _repo) = start_with_modes("", &token, &value);
    let arm = arms.start("fake", "Fix the bug");
    let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    let result = arms
        .app
        .set_session_mode(&arms.session, PermissionMode::Ask)
        .unwrap();
    assert_eq!(result.arms[0].outcome, ModeOutcome::Failed);
    assert_text_redacted(result.arms[0].reason.as_ref().unwrap(), &token, &value);
}

#[test]
fn a_secret_in_a_mode_change_that_fails_after_the_turn_reaches_the_app_redacted() {
    let token = sample::github_token();
    let value = sample::password();
    let turn = "    - ask_permission:\n          tool_call: { toolCallId: run-1, title: Run it, kind: execute }\n          expect: allow_once\n";
    let (arms, _repo) = start_with_modes(turn, &token, &value);
    let arm = arms.start("fake", "Fix the bug");
    let asked: PermissionAsked = arms.next_of(method::PERMISSION_ASKED, &arm);
    let result = arms
        .app
        .set_session_mode(&arms.session, PermissionMode::Ask)
        .unwrap();
    assert_eq!(result.arms[0].outcome, ModeOutcome::AfterTurn);
    arms.app
        .answer_permission(&asked.permission, "allow-once")
        .unwrap();
    let failed = arms.next_where(|notification| {
        notification.method == method::ARM_MODE
            && !notification.params.as_ref().unwrap()["reason"].is_null()
    });
    let mode: ArmMode = params(&failed);
    assert_text_redacted(&mode.reason.unwrap(), &token, &value);
}

#[test]
fn a_secret_in_a_failed_reconnect_reaches_the_app_redacted() {
    let token = sample::github_token();
    let value = sample::password();
    let script = leaky_failure_script(&token, &value);
    let extra = "mcp_reconnect: /mcp reconnect\n";
    let program = Path::new(FAKE_AGENT);
    let (arms, _repo) = start_agent(TempHome::new(), program, &script, extra, &value);
    let error = rpc_error(arms.app.reconnect_mcp_servers("fake"));
    assert_text_redacted(&error.message, &token, &value);
}

#[test]
fn a_secret_in_a_failed_mcp_add_reaches_the_app_redacted() {
    let (secret, last_line) = secret_of_two_lines();
    let home = TempHome::new();
    let program = executable(
        home.path(),
        "agent-cli",
        &format!("echo '{secret}' >&2\nexit 1"),
    );
    let extra = format!(
        "mcp_add: {} mcp add {{name}} -- {{command}}\n",
        program.display()
    );
    let servers = json!({ "mcpServers": { "docs": { "command": "docs-mcp" } } });
    fs::write(home.path().join("mcp.json"), servers.to_string()).unwrap();
    let (arms, _repo) = start_agent(home, Path::new(FAKE_AGENT), HANDSHAKE, &extra, &secret);
    let error = rpc_error(arms.app.add_mcp_server_to_agent("docs", "fake"));
    assert!(error.message.contains(REDACTED), "{}", error.message);
    assert!(!error.message.contains(&last_line), "{}", error.message);
}

#[test]
fn a_secret_of_several_lines_that_the_stderr_limit_cuts_stays_hidden() {
    let (secret, last_line) = secret_of_two_lines();
    let home = TempHome::new();
    let prints = prints_the_secret_at_the_cut(&secret);
    let program = executable(home.path(), "leaky-agent", &format!("{prints}\nexit 1"));
    let (arms, _repo) = start_agent(home, &program, HANDSHAKE, "", &secret);
    let arm = arms.start("fake", "Fix the bug");
    let failed: ArmFailed = arms.next_of(method::ARM_FAILED, &arm);
    assert!(failed.stderr.contains("line"), "{failed:?}");
    assert!(!failed.stderr.contains(&last_line), "{failed:?}");
    assert_eq!(failed.stderr.lines().next(), Some(REDACTED));
}

#[test]
fn a_secret_in_a_failed_adapter_install_reaches_the_app_redacted() {
    let (secret, last_line) = secret_of_two_lines();
    let home = TempHome::new();
    let bin = home.path().join("bin");
    let prints = prints_the_secret_at_the_cut(&secret);
    executable(&bin, "node", "");
    executable(&bin, "npm", &format!("{prints}\nexit 1"));
    executable(
        &bin,
        "curl",
        "while [ \"$1\" != --output ]; do shift; done\nprintf tarball > \"$2\"",
    );
    let checksum: String = Sha256::digest(b"tarball")
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    fs::create_dir_all(home.path().join("agents")).unwrap();
    fs::write(
        home.path().join("agents/acme.yaml"),
        format!("name: acme\nstart:\n    adapter: \"@acme/agent-acp\"\n    version: 1.2.3\n    sha256: {checksum}\n"),
    )
    .unwrap();
    let store = Arc::new(MemorySecretStore::new());
    store.set("deploy-password", &secret).unwrap();
    let takod = TestTakod::start_in(home, |config| {
        config.shipped_agents = Vec::new();
        config.installer = Arc::new(NpmInstaller);
        config.secrets = store;
        config.agent_env.launch_path = bin.into_os_string();
    });
    let app = takod.connect_as(ClientKind::App);
    app.fetch_agent("acme").unwrap();
    let details = loop {
        let changed: Agent = params(&next_notification_named(&app, method::AGENT_CHANGED));
        if changed.state != AgentState::Fetching {
            assert_eq!(
                changed.reason.as_deref(),
                Some("npm stopped with an error.")
            );
            break changed.details.unwrap();
        }
    };
    assert!(details.contains("npm failed: "), "{details}");
    assert!(details.contains(REDACTED), "{details}");
    assert!(!details.contains(&last_line), "{details}");
}
