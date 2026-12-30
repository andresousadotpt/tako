use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use tako_integration::arms::{Arms, rpc_error};
use tako_integration::one_agent::{OneAgent, listed_arm};
use tako_integration::terminals::wait_until;
use tako_protocol::arm::{ArmId, ArmTurnEnded};
use tako_protocol::ghost_prediction::{GhostPrediction, GhostPredictionAskParams, Predictor};
use tako_protocol::types::ClientKind;
use tako_protocol::usage::ArmUsage;
use tako_protocol::{CallError, method};
use tako_testkit::sample;

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");
const AGENT: &str = "fake";
const MODES: &str = "modes:\n    option: mode\n    read_only: { value: plan }\n    accept_edits: { value: write }\n";
const OPTIONS: &str = "configOptions: [{ id: mode, name: Mode, type: select, currentValue: write, options: [{ value: plan, name: Plan }, { value: write, name: Write }] }, { id: effort, name: Effort, category: thought_level, type: select, currentValue: high, options: [{ value: high, name: High }, { value: low, name: Low }] }]";
const LINE: &str = "await sleep(backoff(i))";

fn opens() -> String {
    format!(
        "    - expect: initialize\n    - expect: {{ method: session/new, reply: {{ {OPTIONS} }} }}\n"
    )
}

fn an_arms_turn() -> String {
    format!(
        "steps:\n{}    - expect: session/set_config_option\n    - expect: session/prompt\n    - end_turn\n",
        opens()
    )
}

fn predicts(turns: &str) -> String {
    let low = OPTIONS.replace("currentValue: high", "currentValue: low");
    format!(
        "steps:\n{}    - expect: {{ method: session/set_config_option, params: {{ configId: mode, value: plan }} }}\n    - expect: {{ method: session/set_config_option, params: {{ configId: effort, value: low }}, reply: {{ {low} }} }}\n{turns}",
        opens()
    )
}

fn says(line: &str) -> String {
    format!("    - expect: session/prompt\n    - text: \"{line}\"\n    - end_turn\n")
}

const HANGS: &str = "    - expect: session/prompt\n    - wait_for_cancel\n";

struct Setup {
    agent: OneAgent,
    arms: Arms,
    arm: ArmId,
    worktree: PathBuf,
}

fn setup() -> Setup {
    setup_with(|_| ())
}

fn setup_with(change: impl FnOnce(&mut takod::Config)) -> Setup {
    let agent = OneAgent::with_profile(Path::new(FAKE_AGENT), &an_arms_turn(), MODES);
    let arms = agent.open_with_config(&[agent.repo.path()], change);
    let arm = arms.start(AGENT, "Add a retry");
    let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    let worktree = listed_arm(&arms, &arm).worktree.expect("it has a worktree");
    fs::write(worktree.join("net.ts"), "").unwrap();
    Setup {
        agent,
        arms,
        arm,
        worktree,
    }
}

impl Setup {
    fn usage_log(&self) -> String {
        let folder = self.agent.home.path().join("usage");
        let file = fs::read_dir(folder).unwrap().next().unwrap().unwrap();
        fs::read_to_string(file.path()).unwrap()
    }

    fn params(&self, path: &Path) -> GhostPredictionAskParams {
        GhostPredictionAskParams {
            session: self.arms.session.clone(),
            path: path.to_path_buf(),
            line: 17,
            before: "  } catch (err) {".to_string(),
            after: "  }".to_string(),
        }
    }

    fn ask_in(&self, path: &Path) -> Result<GhostPrediction, CallError> {
        self.arms.app.predict_line(&self.params(path))
    }

    fn ask(&self) -> Result<GhostPrediction, CallError> {
        self.ask_in(&self.worktree.join("net.ts"))
    }

    fn agents_started(&self) -> usize {
        let methods = self.agent.methods();
        methods.iter().filter(|name| *name == "initialize").count()
    }

    fn line_of_the_arm(&self, text: &str) -> GhostPrediction {
        GhostPrediction::Line {
            text: text.to_string(),
            from: Predictor::Arm(self.arm.clone()),
        }
    }
}

#[test]
fn the_arms_agent_writes_each_line_in_one_session_of_its_own() {
    let setup = setup();
    let turns = says(LINE) + &says("one()\\ntwo()");
    setup.agent.write_script(&predicts(&turns));
    let token = sample::github_token();
    let mut params = setup.params(&setup.worktree.join("net.ts"));
    params.before = format!("const token = '{token}'\n{}", params.before);
    let first = setup.arms.app.predict_line(&params).unwrap();
    assert_eq!(first, setup.line_of_the_arm(LINE));
    assert_eq!(setup.ask().unwrap(), GhostPrediction::Nothing);
    assert_eq!(setup.agents_started(), 2);
    let prompts = setup.agent.prompts_sent();
    assert_eq!(prompts.len(), 3);
    assert!(prompts[1].contains("net.ts. Write line 18"), "{prompts:?}");
    assert!(prompts[1].contains("  } catch (err) {\nyour-line-"));
    assert!(!prompts[1].contains(&token));
}

#[test]
fn a_file_with_secrets_or_a_deny_rule_is_never_sent() {
    let setup = setup();
    let rules = "permissions:\n    deny:\n        - read(prices.ts)\n";
    fs::write(setup.agent.home.path().join("settings.yaml"), rules).unwrap();
    wait_until("takod reads the rule", || {
        let settings = setup.arms.app.get_settings().unwrap();
        settings.values.get("permissions").is_some()
    });
    for (file, link) in [(".env", "link.ts"), ("prices.ts", "costs.ts")] {
        fs::write(setup.worktree.join(file), "").unwrap();
        std::os::unix::fs::symlink(file, setup.worktree.join(link)).unwrap();
    }
    for name in [".env", "link.ts", "prices.ts", "costs.ts"] {
        let answer = setup.ask_in(&setup.worktree.join(name)).unwrap();
        assert_eq!(answer, GhostPrediction::NotInThisFile, "{name}");
    }
    assert_eq!(setup.agents_started(), 1);
}

#[test]
fn a_file_outside_the_session_is_refused() {
    let setup = setup();
    let other = tempfile::tempdir().unwrap();
    fs::write(other.path().join("net.ts"), "").unwrap();
    rpc_error(setup.ask_in(&other.path().join("net.ts")));
    assert_eq!(setup.agents_started(), 1);
}

#[test]
fn every_request_to_use_a_tool_is_refused() {
    let setup = setup();
    let asks = format!(
        "    - expect: session/prompt\n    - ask_permission:\n          tool_call: {{ toolCallId: read, title: Read, kind: read, locations: [{{ path: {} }}] }}\n          expect: cancelled\n    - text: \"{LINE}\"\n    - end_turn\n",
        setup.worktree.join("README.md").display()
    );
    setup.agent.write_script(&predicts(&asks));
    assert_eq!(setup.ask().unwrap(), setup.line_of_the_arm(LINE));
}

#[test]
fn an_agent_that_crashes_gives_a_reason_and_the_next_line_a_new_one() {
    let setup = setup();
    let crash = "    - expect: session/prompt\n    - crash\n";
    setup.agent.write_script(&predicts(crash));
    let error = rpc_error(setup.ask());
    assert!(error.message.contains("stopped"), "{}", error.message);
    setup.agent.write_script(&predicts(&says(LINE)));
    assert_eq!(setup.ask().unwrap(), setup.line_of_the_arm(LINE));
}

#[test]
fn only_the_newest_line_waits_for_a_slow_agent() {
    let setup = setup_with(|config| config.ghost_predictions.answer = Duration::from_secs(3));
    setup.agent.write_script(&predicts(HANGS));
    let path = setup.worktree.join("net.ts");
    let ask = || {
        let app = setup.arms.takod.connect_as(ClientKind::App);
        let params = setup.params(&path);
        thread::spawn(move || app.predict_line(&params))
    };
    let slow = ask();
    wait_until("the first prompt", || setup.agent.prompts_sent().len() == 2);
    setup.agent.write_script(&predicts(&says(LINE)));
    let replaced = ask();
    thread::sleep(Duration::from_millis(300));
    let newest = ask();
    let error = rpc_error(slow.join().unwrap());
    assert!(
        error.message.ends_with("didn't answer in 3 seconds"),
        "{}",
        error.message
    );
    assert_eq!(replaced.join().unwrap().unwrap(), GhostPrediction::Nothing);
    assert_eq!(newest.join().unwrap().unwrap(), setup.line_of_the_arm(LINE));
}

#[test]
fn an_unused_agent_stops() {
    let setup = setup_with(|config| config.ghost_predictions.unused = Duration::from_millis(200));
    setup.agent.write_script(&predicts(&says(LINE)));
    assert_eq!(setup.ask().unwrap(), setup.line_of_the_arm(LINE));
    thread::sleep(Duration::from_secs(1));
    assert_eq!(setup.ask().unwrap(), setup.line_of_the_arm(LINE));
    assert_eq!(setup.agents_started(), 3);
}

#[test]
fn your_own_folder_uses_the_sessions_agent() {
    let setup = setup();
    setup.agent.write_script(&predicts(&says(LINE)));
    let answer = setup.ask_in(&setup.agent.repo.path().join("README.md"));
    let GhostPrediction::Line { text, from } = answer.unwrap() else {
        panic!("it has a line");
    };
    assert_eq!(text, LINE);
    assert!(matches!(from, Predictor::Agent(_)), "{from:?}");
    assert!(!setup.agent.home.path().join("arm-folders.yaml").exists());
}

#[test]
fn the_tokens_of_a_line_count_for_the_agent_and_not_for_the_arm() {
    let setup = setup();
    let turn = says(LINE).replace("- end_turn", "- end_turn_with_tokens: 700");
    setup.agent.write_script(&predicts(&turn));
    setup.ask().unwrap();
    let used = setup
        .arms
        .app
        .sum_usage_log("2020-01-01T00:00:00Z")
        .unwrap();
    assert_eq!(used.agents[0].tokens, Some(700));
    let arm = listed_arm(&setup.arms, &setup.arm);
    assert_eq!(arm.usage, Some(ArmUsage::default()));
    assert!(setup.usage_log().contains(r#""arm":"ghost_prediction""#));
}
