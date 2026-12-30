use std::fs;
use std::path::Path;

use tako_integration::TestTakod;
use tako_integration::arms::{Arms, FakeAgent, script_path, write_agents};
use tako_integration::git::repo_with_readme;
use tako_protocol::activity::{ActivityChanged, TurnState};
use tako_protocol::arm::{
    ArmFailed, ArmId, ArmParams, ArmPaused, ArmStartParams, ArmTurnEnded, ArmUpdate,
};
use tako_protocol::method;
use tako_testkit::TempHome;

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");

const HANDSHAKE: &str = "steps:\n    - expect: initialize\n    - expect: session/new\n";

const TURN: &str = "    - expect: session/prompt\n    - end_turn\n";

const PAST: &str = "data: { resetsAt: \"2000-01-01T00:00:00Z\" }";

struct Running {
    arms: Arms,
    _repo: tempfile::TempDir,
}

impl std::ops::Deref for Running {
    type Target = Arms;

    fn deref(&self) -> &Arms {
        &self.arms
    }
}

impl Running {
    fn start_with_script(&self, agent: &str, script: &str) -> ArmId {
        self.write_script(agent, script);
        self.start(agent, "Fix the bug")
    }

    fn write_script(&self, agent: &str, script: &str) {
        fs::write(script_path(self.takod.home(), agent), script).unwrap();
    }

    fn turn_ends_with(&self, arm: &ArmId, stop_reason: &str) {
        let ended: ArmTurnEnded = self.next_of(method::ARM_TURN_ENDED, arm);
        assert_eq!(ended.stop_reason, stop_reason);
    }

    fn gets_its_prompt(&self, arm: &ArmId) {
        let _: ArmParams = self.next_of(method::ARM_TURN_STARTED, arm);
        self.next_where(|notification| {
            notification.method == method::ACTIVITY_CHANGED && {
                let changed: ActivityChanged = tako_integration::arms::params(notification);
                changed.row.arm == *arm && matches!(changed.row.state, TurnState::Works { .. })
            }
        });
    }

    fn goes_on(&self, arm: &ArmId) {
        self.app.prompt_arm(arm, "Add a test").unwrap();
        self.turn_ends_with(arm, "end_turn");
    }
}

fn fake(name: &str) -> FakeAgent<'_> {
    FakeAgent {
        name,
        script: HANDSHAKE,
        extra: "",
    }
}

fn running() -> Running {
    let home = TempHome::new();
    write_agents(
        home.path(),
        Path::new(FAKE_AGENT),
        &[fake("fake"), fake("other")],
    );
    let takod = TestTakod::start_in(home, |config| config.shipped_agents = Vec::new());
    let repo = repo_with_readme("# api\n");
    Running {
        arms: Arms::open(takod, &[repo.path()]),
        _repo: repo,
    }
}

fn limited_until(resets: &str, then: &str) -> String {
    format!(
        "{HANDSHAKE}    - expect: session/prompt\n    - error:\n          code: -32003\n          message: Rate limit reached\n          {resets}\n{then}"
    )
}

fn calm_arm(arms: &Running) -> ArmId {
    let calm = arms.start_with_script("fake", &format!("{HANDSHAKE}{TURN}{TURN}"));
    arms.turn_ends_with(&calm, "end_turn");
    calm
}

fn limited_arm(arms: &Running, resets: &str, then: &str) -> ArmId {
    let limited = arms.start_with_script("fake", &limited_until(resets, then));
    let _: ArmPaused = arms.next_of(method::ARM_PAUSED, &limited);
    limited
}

#[test]
fn another_error_in_the_first_turn_after_a_limit_lets_every_arm_go_on() {
    let arms = running();
    let calm = calm_arm(&arms);
    let fails_once = format!(
        "    - expect: session/prompt\n    - error: {{ code: -32603, message: Tool crashed }}\n{TURN}"
    );
    let limited = limited_arm(&arms, PAST, &fails_once);
    let failed: ArmFailed = arms.next_of(method::ARM_TURN_FAILED, &limited);
    assert_eq!(failed.message, "Tool crashed");
    arms.goes_on(&calm);
    arms.goes_on(&limited);
}

#[test]
fn a_crash_in_the_first_turn_after_a_limit_lets_the_other_arm_go_on() {
    let arms = running();
    let calm = calm_arm(&arms);
    let crashes = "    - expect: session/prompt\n    - crash\n";
    let limited = limited_arm(&arms, PAST, crashes);
    let failed: ArmFailed = arms.next_of(method::ARM_FAILED, &limited);
    assert_eq!(failed.message, "fake stopped.");
    arms.goes_on(&calm);
}

#[test]
fn stopping_the_first_turn_after_a_limit_lets_the_other_arm_go_on() {
    let arms = running();
    let calm = calm_arm(&arms);
    let waits = "    - expect: session/prompt\n    - wait_for_cancel\n";
    let limited = limited_arm(&arms, PAST, waits);
    let _: ArmParams = arms.next_of(method::ARM_RESUMED, &limited);
    arms.app.stop_arm(&limited).unwrap();
    arms.goes_on(&calm);
}

#[test]
fn canceling_the_first_turn_after_a_limit_lets_every_arm_go_on() {
    let arms = running();
    let calm = calm_arm(&arms);
    let waits = format!("    - expect: session/prompt\n    - wait_for_cancel\n{TURN}");
    let limited = limited_arm(&arms, PAST, &waits);
    arms.gets_its_prompt(&limited);
    arms.app.cancel_arm(&limited).unwrap();
    arms.turn_ends_with(&limited, "cancelled");
    arms.goes_on(&calm);
    arms.goes_on(&limited);
}

#[test]
fn canceling_the_first_turn_while_it_waits_for_the_worktree_lets_the_other_arm_go_on() {
    let arms = running();
    let calm = calm_arm(&arms);
    let limited = limited_arm(&arms, "resets_in_seconds: 4", TURN);
    arms.write_script(
        "other",
        &format!(
            "{HANDSHAKE}    - expect: session/prompt\n    - text: Writing\n    - wait_for_cancel\n"
        ),
    );
    let shares_the_worktree = ArmStartParams {
        worktree_of: Some(limited.clone()),
        ..arms.params(None, "other", "Write")
    };
    let writer = arms.app.start_arm(&shares_the_worktree).unwrap().arm;
    arms.next_where(|notification| {
        notification.method == method::ARM_UPDATE && {
            let update: ArmUpdate = tako_integration::arms::params(notification);
            update.arm == writer && update.update["sessionUpdate"] == "agent_message_chunk"
        }
    });
    let _: ArmParams = arms.next_of(method::ARM_TURN_STARTED, &limited);
    arms.app.cancel_arm(&limited).unwrap();
    arms.turn_ends_with(&limited, "cancelled");
    arms.goes_on(&calm);
}
