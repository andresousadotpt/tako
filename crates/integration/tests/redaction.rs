use std::path::Path;
use std::sync::Arc;

use serde_json::Value;
use tako_integration::TestTakod;
use tako_integration::arms::{Arms, FakeAgent, arm_of, params, write_agents};
use tako_integration::git::repo_with_readme;
use tako_platform::secrets::SecretStore;
use tako_protocol::arm::{ArmFailed, ArmId, ArmTurnEnded, ArmUpdate};
use tako_protocol::method;
use tako_protocol::permission::{PermissionAsked, PermissionClosed};
use tako_redact::REDACTED;
use tako_testkit::{MemorySecretStore, TempHome, sample};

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
    let home = TempHome::new();
    let agent = FakeAgent {
        name: "fake",
        script,
        extra: "",
    };
    write_agents(home.path(), Path::new(FAKE_AGENT), &[agent]);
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
