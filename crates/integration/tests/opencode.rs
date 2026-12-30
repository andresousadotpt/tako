use std::fs::{self, Permissions};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use serde_json::{Value, json};
use tako_integration::TestTakod;
use tako_integration::arms::{Arms, FakeAgent, write_agents};
use tako_integration::git::repo_with_readme;
use tako_protocol::arm::{ArmStarted, ArmTurnEnded};
use tako_protocol::method;
use tako_testkit::TempHome;

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");
const PROFILE: &str = include_str!("../../takod/agents/opencode.yaml");
const SETTINGS: &str = "permissions:\n    allow:\n        - mcp(linear/list_issues)\n    deny:\n        - run(curl *)\n        - read(prices.ts)\n";

const HANDSHAKE: &str = "steps:\n    - expect: initialize\n    - expect:\n          method: session/new\n          reply:\n              configOptions:\n                  - { id: mode, name: Mode, type: select, currentValue: build, options: [{ value: build, name: Build }, { value: tako-ask, name: Ask }, { value: tako-accept-edits, name: Edits }] }\n    - expect:\n          method: session/set_config_option\n          params: { configId: mode, value: tako-accept-edits }\n    - expect: session/prompt\n";

fn asks(tool_call: &Value, expect: &str) -> String {
    format!("    - ask_permission:\n          tool_call: {tool_call}\n          expect: {expect}\n")
}

fn modes_requests_and_deny_rules() -> &'static str {
    let start = PROFILE.find("\nmodes:\n").unwrap() + 1;
    &PROFILE[start..]
}

#[test]
fn opencode_starts_in_takos_mode_with_your_deny_rules_and_answers_from_your_rules() {
    let home = TempHome::new();
    fs::write(home.path().join("settings.yaml"), SETTINGS).unwrap();
    let program = home.path().join("prints-its-config");
    let printer = format!(
        "#!/bin/sh\nprintf '%s' \"$OPENCODE_CONFIG_CONTENT\" > config.json\nexec '{FAKE_AGENT}' \"$@\"\n"
    );
    fs::write(&program, printer).unwrap();
    fs::set_permissions(&program, Permissions::from_mode(0o755)).unwrap();
    let script = [
        HANDSHAKE.to_string(),
        asks(
            &json!({ "toolCallId": "a", "name": "shell", "title": "curl x", "kind": "execute", "rawInput": { "command": "curl x" } }),
            "reject_once",
        ),
        asks(
            &json!({ "toolCallId": "b", "name": "linear_list_issues", "title": "linear_list_issues", "kind": "other", "rawInput": {} }),
            "allow_once",
        ),
        "    - end_turn\n".to_string(),
    ]
    .concat();
    let agent = FakeAgent {
        name: "opencode",
        script: &script,
        extra: modes_requests_and_deny_rules(),
    };
    write_agents(home.path(), &program, &[agent]);
    let takod = TestTakod::start_in(home, |config| config.shipped_agents = Vec::new());
    let repo = repo_with_readme("# api\n");
    let arms = Arms::open(takod, &[repo.path()]);
    let arm = arms.start("opencode", "Hello");
    let started: ArmStarted = arms.next_of(method::ARM_STARTED, &arm);
    let ended: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    assert_eq!(ended.stop_reason, "end_turn");
    let config = read_config(&started.folder);
    let agents = config["agents"].as_object().unwrap();
    assert!(agents.contains_key("tako-accept-edits"));
    let policies = config["policies"].as_array().unwrap();
    for resource in ["shell:curl *", "read:prices.ts", "read:**/prices.ts"] {
        let policy = json!({ "action": "tool.use", "resource": resource, "effect": "deny" });
        assert!(policies.contains(&policy), "{resource} isn't denied");
    }
}

fn read_config(folder: &Path) -> Value {
    let text = fs::read_to_string(folder.join("config.json")).unwrap();
    serde_json::from_str(&text).unwrap()
}
