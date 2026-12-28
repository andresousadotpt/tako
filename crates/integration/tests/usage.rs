use std::fs;
use std::path::Path;
use std::time::Duration;

use serde_json::{Value, json};
use tako_integration::arms::{Arms, rpc_error};
use tako_integration::one_agent::{AGENT, OneAgent, listed_arm, texts};
use tako_protocol::arm::{ArmId, ArmTurnEnded};
use tako_protocol::usage::{ArmUsage, ArmUsageChanged, ContextUse, TokensUsed, UsageLogSumResult};
use tako_protocol::{code, method};

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");
const HANDSHAKE: &str = "steps:\n    - expect: initialize\n    - expect: session/new\n";
const LONG_AGO: &str = "2020-01-01T00:00:00Z";
const FAR_AWAY: &str = "2099-01-01T00:00:00Z";

fn context(used: u64) -> String {
    format!(
        "    - send: {{ sessionUpdate: usage_update, used: {used}, size: 200000, cost: {{ amount: 0.2, currency: USD }} }}\n"
    )
}

fn turn(inside: &str, end: &str) -> String {
    format!("    - expect: session/prompt\n{inside}    - {end}\n")
}

fn agent(turns: &str) -> OneAgent {
    OneAgent::new(Path::new(FAKE_AGENT), &format!("{HANDSHAKE}{turns}"))
}

fn usage(used: u64, tokens: Option<u64>) -> ArmUsage {
    ArmUsage {
        context: Some(ContextUse {
            used,
            size: 200_000,
        }),
        tokens,
    }
}

fn next_usage(arms: &Arms, arm: &ArmId) -> ArmUsage {
    let changed: ArmUsageChanged = arms.next_of(method::ARM_USAGE, arm);
    changed.usage
}

fn turn_ends(arms: &Arms, arm: &ArmId) {
    let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, arm);
}

fn used_since(arms: &Arms, since: &str) -> UsageLogSumResult {
    arms.app.sum_usage_log(since).unwrap()
}

fn by_the_agent(tokens: Option<u64>) -> UsageLogSumResult {
    UsageLogSumResult {
        agents: vec![TokensUsed {
            name: AGENT.to_string(),
            tokens,
        }],
        bots: Vec::new(),
    }
}

fn two_turns() -> OneAgent {
    agent(
        &(turn(&context(84_210), "end_turn_with_tokens: 100")
            + &turn(&context(90_000), "end_turn_with_tokens: 20")),
    )
}

fn after_two_turns(agent: &OneAgent) -> (Arms, ArmId) {
    let arms = agent.open();
    let arm = arms.start(AGENT, "Fix the secret bug");
    turn_ends(&arms, &arm);
    arms.app.prompt_arm(&arm, "Add a test").unwrap();
    turn_ends(&arms, &arm);
    (arms, arm)
}

#[test]
fn the_context_and_the_total_change_while_an_arm_runs() {
    let agent = two_turns();
    let arms = agent.open();
    let arm = arms.start(AGENT, "Fix the bug");
    assert_eq!(next_usage(&arms, &arm), usage(84_210, None));
    assert_eq!(next_usage(&arms, &arm), usage(84_210, Some(100)));
    arms.app.prompt_arm(&arm, "Add a test").unwrap();
    assert_eq!(next_usage(&arms, &arm), usage(90_000, Some(100)));
    assert_eq!(next_usage(&arms, &arm), usage(90_000, Some(120)));
    assert_eq!(
        listed_arm(&arms, &arm).usage,
        Some(usage(90_000, Some(120)))
    );
    let history = arms.app.arm_history(&arm).unwrap().updates;
    assert_eq!(texts(&history), ["Fix the bug", "Add a test"]);
}

#[test]
fn many_updates_reach_the_app_as_a_few() {
    let updates: String = (1..=200).map(|used| context(used * 100)).collect();
    let agent = agent(&turn(&updates, "end_turn_with_tokens: 5"));
    let arms = agent.open();
    let started = std::time::Instant::now();
    let arm = arms.start(AGENT, "Fix the bug");
    let seen = arms.until(|note| note.method == method::ARM_TURN_ENDED);
    let sent = seen.iter().filter(|note| note.method == method::ARM_USAGE);
    let quarters = started.elapsed().as_millis() / Duration::from_millis(250).as_millis();
    let most = quarters as usize + 3;
    let count = sent.count();
    assert!(count <= most, "{count} in {quarters} quarters of a second");
    assert_eq!(listed_arm(&arms, &arm).usage, Some(usage(20_000, Some(5))));
}

#[test]
fn deleting_the_cache_keeps_the_usage_history() {
    let agent = two_turns();
    let (arms, arm) = after_two_turns(&agent);
    drop(arms);
    let cache = takod::Config::new(agent.home.path().to_path_buf()).cache;
    assert!(cache.join("usage.db").exists());
    fs::remove_dir_all(cache).unwrap();
    let arms = agent.open();
    assert_eq!(
        listed_arm(&arms, &arm).usage,
        Some(usage(90_000, Some(120)))
    );
    assert_eq!(used_since(&arms, LONG_AGO), by_the_agent(Some(120)));
}

#[test]
fn an_agent_that_reports_nothing_shows_as_not_reported() {
    let agent = agent(&turn("", "end_turn"));
    let arms = agent.open();
    let arm = arms.start(AGENT, "Fix the bug");
    assert_eq!(next_usage(&arms, &arm), ArmUsage::default());
    assert_eq!(used_since(&arms, LONG_AGO), by_the_agent(None));
}

#[test]
fn the_sum_starts_at_the_time_you_ask_for() {
    let agent = two_turns();
    let (arms, _) = after_two_turns(&agent);
    assert_eq!(used_since(&arms, LONG_AGO), by_the_agent(Some(120)));
    assert_eq!(used_since(&arms, FAR_AWAY), UsageLogSumResult::default());
    let error = rpc_error(arms.app.sum_usage_log("last week"));
    assert_eq!(error.code, code::INVALID_PARAMS);
}

#[test]
fn the_log_holds_counts_and_names_and_no_prompt() {
    let agent = two_turns();
    let (arms, arm) = after_two_turns(&agent);
    let folder = agent.home.path().join("usage");
    let file = fs::read_dir(folder).unwrap().next().unwrap().unwrap();
    let text = fs::read_to_string(file.path()).unwrap();
    assert!(!text.contains("secret") && !text.contains("cost"), "{text}");
    let mut first: Value = serde_json::from_str(text.lines().next().unwrap()).unwrap();
    let at = first.as_object_mut().unwrap().remove("at").unwrap();
    assert_eq!(
        file.file_name().to_string_lossy(),
        format!("{}.jsonl", &at.as_str().unwrap()[..7])
    );
    assert_eq!(
        first,
        json!({
            "session": arms.session, "arm": arm, "agent": AGENT, "model": null, "effort": null,
            "bot": null, "tokens": 100, "used": 84210, "size": 200000
        })
    );
}
