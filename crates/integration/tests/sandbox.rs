use std::fs;
use std::path::Path;
use std::sync::Arc;

use serde_json::{Value, json};
use tako_integration::TestTakod;
use tako_integration::arms::{Arms, FakeAgent, write_agents};
use tako_integration::git::repo_with_readme;
use tako_protocol::arm::ArmTurnEnded;
use tako_protocol::method;
use tako_testkit::TempHome;

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");
const SANDBOX_ON: &str = "sandbox:\n    on:\n        meta:\n            fake.sandbox:\n                enabled: true\n    off:\n        meta:\n            fake.sandbox:\n                enabled: false\n";

fn script(log: &Path) -> String {
    format!(
        "log: {}\nsteps:\n    - expect: initialize\n    - expect: session/new\n    - expect: session/prompt\n    - end_turn\n",
        serde_json::to_string(&log.display().to_string()).unwrap()
    )
}

fn meta_of_an_arm(extra: &str) -> Value {
    let home = Arc::new(TempHome::new());
    let log = home.path().join("requests.jsonl");
    let script = script(&log);
    let agent = FakeAgent {
        name: "fake",
        script: &script,
        extra,
    };
    write_agents(home.path(), Path::new(FAKE_AGENT), &[agent]);
    let repo = repo_with_readme("# api\n");
    let takod = TestTakod::start_shared(home, |config| config.shipped_agents = Vec::new());
    let arms = Arms::open(takod, &[repo.path()]);
    let arm = arms.start("fake", "Fix the bug");
    let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    fs::read_to_string(&log)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .find(|request| request["method"] == "session/new")
        .expect("the fake agent got no session/new")["params"]["_meta"]
        .clone()
}

#[test]
fn an_arm_turns_on_the_agents_own_sandbox() {
    assert_eq!(
        meta_of_an_arm(SANDBOX_ON),
        json!({ "fake": { "sandbox": { "enabled": true } } })
    );
}

#[test]
fn an_agent_with_no_sandbox_field_gets_nothing() {
    assert_eq!(meta_of_an_arm(""), Value::Null);
}
