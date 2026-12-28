use gpui::TestAppContext;
use serde_json::{Value, json};
use tako_protocol::method;
use tako_testkit::FakeTakod;

use super::side_pane::narrow::resize;
use super::{API_FOLDER, Harness, api_session, listed_arm, ready_agent, session};
use crate::settings_page::sections::Section;

fn usage(used: Option<u64>, tokens: Option<u64>) -> Value {
    let context = used.map(|used| json!({"used": used, "size": 200_000}));
    json!({"context": context, "tokens": tokens})
}

fn arm(name: &str, usage: Value) -> Value {
    let mut arm = listed_arm(name, "claude-code", true);
    arm["usage"] = usage;
    arm
}

fn open(arms: Vec<Value>, cx: &mut TestAppContext) -> Harness {
    let takod = FakeTakod::new();
    takod.set_sessions(vec![session("api", API_FOLDER)]);
    takod.set_reply(method::SESSION_GET, api_session(arms));
    takod.set_reply(
        method::AGENT_LIST,
        json!({"agents": [ready_agent("claude-code")]}),
    );
    let harness = Harness::start_with(cx, takod, true);
    harness.click("session-api", cx);
    harness
}

fn changes(harness: &Harness, arm: &str, usage: Value, cx: &mut TestAppContext) {
    let params = json!({"arm": arm, "usage": usage});
    harness.takod.notify_app(method::ARM_USAGE, Some(params));
    cx.run_until_parked();
}

#[gpui::test]
fn the_ring_and_the_total_show_once_the_agent_reports(cx: &mut TestAppContext) {
    let arms = vec![listed_arm("writer-1", "claude-code", true)];
    let harness = open(arms, cx);
    assert!(!harness.is_on_screen("context-ring-writer-1", cx));
    assert!(!harness.is_on_screen("tokens-used", cx));
    changes(&harness, "writer-1", usage(Some(84_210), None), cx);
    assert!(harness.is_on_screen("context-ring-writer-1", cx));
    assert!(!harness.is_on_screen("tokens-used", cx));
    changes(&harness, "writer-1", usage(Some(84_210), Some(900)), cx);
    assert!(harness.is_on_screen("tokens-used", cx));
}

#[gpui::test]
fn the_card_shows_what_the_arm_used(cx: &mut TestAppContext) {
    let arms = vec![
        arm("writer-1", usage(Some(84_210), Some(236_000))),
        arm("skeptic-1", usage(None, None)),
        listed_arm("tester-1", "claude-code", true),
    ];
    let harness = open(arms, cx);
    assert!(!harness.is_on_screen("context-ring-skeptic-1", cx));
    harness.hover("arm-chip-writer-1", cx);
    assert!(harness.is_on_screen("usage-writer-1", cx));
    harness.hover("arm-chip-skeptic-1", cx);
    assert!(harness.is_on_screen("usage-skeptic-1", cx));
    harness.hover("arm-chip-tester-1", cx);
    assert!(harness.is_on_screen("arm-card-tester-1", cx));
    assert!(!harness.is_on_screen("usage-tester-1", cx));
}

#[gpui::test]
fn the_total_hides_in_a_narrow_window(cx: &mut TestAppContext) {
    let arms = vec![arm("writer-1", usage(Some(84_210), Some(236_000)))];
    let harness = open(arms, cx);
    resize(&harness, 1440., cx);
    assert!(harness.is_on_screen("tokens-used", cx));
    resize(&harness, 900., cx);
    assert!(!harness.is_on_screen("tokens-used", cx));
    assert!(harness.is_on_screen("open-in-terminal", cx));
}

fn settings(used: Value, cx: &mut TestAppContext) -> Harness {
    let takod = FakeTakod::new();
    takod.set_reply(method::USAGE_LOG_SUM, used);
    let harness = Harness::start_with(cx, takod, true);
    harness.click("open-settings", cx);
    harness.click(Section::AgentsAndModels.id(), cx);
    harness
}

#[gpui::test]
fn settings_list_the_tokens_of_each_agent_and_bot(cx: &mut TestAppContext) {
    let used = json!({
        "agents": [{"name": "claude-code", "tokens": 2_400_000}, {"name": "my-agent", "tokens": null}],
        "bots": [{"name": "triage", "tokens": 42_000}],
    });
    let harness = settings(used, cx);
    for row in [
        "tokens-of-claude-code",
        "tokens-of-my-agent",
        "tokens-of-triage",
    ] {
        assert!(harness.is_on_screen(row, cx), "{row}");
    }
    assert!(!harness.is_on_screen("no-tokens-yet", cx));
}

#[gpui::test]
fn settings_say_when_no_arm_has_run_this_week(cx: &mut TestAppContext) {
    let harness = settings(json!({"agents": [], "bots": []}), cx);
    assert!(harness.is_on_screen("no-tokens-yet", cx));
}
