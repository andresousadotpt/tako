use std::path::Path;

use serde_json::json;
use tako_integration::arms::Arms;
use tako_integration::loops::{Actor, LoopTest, turn};
use tako_integration::one_agent::{AGENT, OneAgent};
use tako_protocol::activity::{
    ActivityChanged, ActivityRow, EndedTurn, HowItEnded, LinesChanged, TurnState,
};
use tako_protocol::arm::{ArmFailed, ArmId, ArmPaused, ArmTurnEnded};
use tako_protocol::method;
use takod::ReadsTheWorktree;

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");
const HANDSHAKE: &str = "steps:\n    - expect: initialize\n    - expect: session/new\n";
const PROMPT: &str = "    - expect: session/prompt\n";
const END: &str = "    - end_turn\n";
const JUDGED: &str = "name: ship\nstages:\n    - stage: write\n      arms: [maker]\n    - stage: test\n      arms: [tester]\n";

fn agent(turns: &str) -> OneAgent {
    OneAgent::new(Path::new(FAKE_AGENT), &format!("{HANDSHAKE}{turns}"))
}

fn open(agent: &OneAgent) -> Arms {
    agent.open_with_config(&[agent.repo.path()], |config| {
        config.reads_the_worktree = ReadsTheWorktree::BeforeThePrompt;
    })
}

fn tool_call(id: &str, kind: &str, title: &str, path: &Path) -> String {
    let update = json!({
        "sessionUpdate": "tool_call",
        "toolCallId": id,
        "title": title,
        "kind": kind,
        "locations": [{"path": path}],
    });
    format!("    - send: {update}\n")
}

fn write(path: &str, text: &str) -> String {
    format!("    - write: {{ path: {path}, text: {} }}\n", json!(text))
}

fn rows(arms: &Arms) -> Vec<ActivityRow> {
    arms.app.list_activity(&arms.session).unwrap().rows
}

fn ended(row: &ActivityRow) -> &EndedTurn {
    match &row.state {
        TurnState::Ended(turn) => turn,
        TurnState::Works { .. } => panic!("the turn still runs: {row:?}"),
    }
}

fn after_one_turn(turns: &str) -> (OneAgent, Arms, ArmId) {
    let agent = agent(turns);
    let arms = open(&agent);
    let arm = arms.start(AGENT, "Fix the bug");
    let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    (agent, arms, arm)
}

#[test]
fn a_turn_that_writes_has_its_actions_and_its_lines() {
    let edits = tool_call("1", "edit", "Edit README.md", Path::new("README.md"));
    let turns = format!(
        "{PROMPT}{edits}{}{END}",
        write("README.md", "# api\nRetry.\nTwice.\n")
    );
    let (_agent, arms, arm) = after_one_turn(&turns);
    let row = rows(&arms).remove(0);
    assert_eq!((row.turn, row.actions, &row.arm), (1, 1, &arm));
    assert_eq!(
        (row.name.as_str(), row.arm_file.as_deref()),
        (arm.0.as_str(), None)
    );
    let turn = ended(&row);
    assert_eq!((turn.how, turn.says.as_deref()), (HowItEnded::Done, None));
    let changed = LinesChanged {
        files: 1,
        only_file: Some("README.md".to_string()),
        added: 2,
        removed: 0,
    };
    assert_eq!(turn.changed, Some(changed));
}

#[test]
fn the_app_sees_what_an_arm_does_while_it_works() {
    let reads = tool_call("1", "read", "Read README.md", Path::new("README.md"));
    let agent = agent(&format!("{PROMPT}{reads}    - wait_for_cancel\n"));
    let arms = open(&agent);
    let arm = arms.start(AGENT, "Fix the bug");
    let works_on = |does: Option<&str>| {
        let state = TurnState::Works {
            does: does.map(str::to_string),
        };
        arms.next_where(|note| {
            let params = note.params.clone().unwrap_or_default();
            note.method == method::ACTIVITY_CHANGED
                && serde_json::from_value::<ActivityChanged>(params)
                    .is_ok_and(|changed| changed.row.arm == arm && changed.row.state == state)
        })
    };
    works_on(None);
    works_on(Some("Read README.md"));
    arms.app.cancel_arm(&arm).unwrap();
    let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    let row = rows(&arms).remove(0);
    let turn = ended(&row);
    assert_eq!((turn.how, turn.files_read), (HowItEnded::Stopped, 1));
}

#[test]
fn an_agent_that_quits_leaves_a_failed_row() {
    let (_agent, arms, arm) = {
        let agent = agent(&format!("{PROMPT}    - crash\n"));
        let arms = open(&agent);
        let arm = arms.start(AGENT, "Fix the bug");
        (agent, arms, arm)
    };
    let failed: ArmFailed = arms.next_of(method::ARM_FAILED, &arm);
    let row = rows(&arms).remove(0);
    let turn = ended(&row);
    assert_eq!(turn.how, HowItEnded::Failed);
    assert_eq!(turn.says.as_deref(), Some(failed.message.as_str()));
}

#[test]
fn a_paused_turn_keeps_its_row() {
    let limited = "    - error:\n          code: -32003\n          message: Rate limit reached\n          data: { resetsAt: \"2999-01-01T00:00:00Z\" }\n";
    let agent = agent(&format!("{PROMPT}{limited}"));
    let arms = open(&agent);
    let arm = arms.start(AGENT, "Fix the bug");
    let _: ArmPaused = arms.next_of(method::ARM_PAUSED, &arm);
    let row = rows(&arms).remove(0);
    assert_eq!(row.state, TurnState::Works { does: None });
    arms.app.stop_arm(&arm).unwrap();
    assert_eq!(ended(&rows(&arms)[0]).how, HowItEnded::Stopped);
}

#[test]
fn the_rows_stay_after_a_restart_and_go_with_the_session() {
    let turns = format!("{PROMPT}{END}{PROMPT}{END}");
    let (agent, arms, arm) = after_one_turn(&turns);
    arms.app.prompt_arm(&arm, "Add a test").unwrap();
    let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    let before = rows(&arms);
    assert_eq!(before.len(), 2);
    let file = agent.home.path().join("sessions").join(&arms.session.0);
    let file = file.join("activity.jsonl");
    assert!(file.exists());
    let session = arms.session.clone();
    drop(arms);
    let arms = open(&agent);
    let after = arms.app.list_activity(&session).unwrap().rows;
    assert_eq!(after, before);
}

#[test]
fn an_arm_in_a_loop_has_its_name_and_the_first_sentence_of_its_summary() {
    let writes = turn(&write("client.rs", "fn retry() {}\n"), "Added a retry.");
    let tests = turn("", "\"All 14 tests pass. I ran them twice.\"");
    let test = LoopTest::start(
        FAKE_AGENT,
        JUDGED,
        &[
            Actor {
                name: "maker",
                fields: "tools: [read, edit]",
                turns: &writes,
            },
            Actor {
                name: "tester",
                fields: "tools: [read]",
                turns: &tests,
            },
        ],
    );
    test.until_run_has("is: done");
    let rows = rows(&test.arms);
    let says: Vec<_> = rows
        .iter()
        .map(|row| (row.arm_file.as_deref(), ended(row).says.as_deref()))
        .collect();
    assert_eq!(
        says,
        [
            (Some("maker"), Some("Added a retry.")),
            (Some("tester"), Some("All 14 tests pass."))
        ]
    );
    assert_eq!(ended(&rows[1]).changed, None);
}
