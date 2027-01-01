use std::fs;
use std::path::Path;
use std::thread;
use std::time::Instant;

use serde_json::Value;
use tako_integration::WAIT;
use tako_integration::arms::rpc_error;
use tako_integration::git::git;
use tako_protocol::bot::BotRunState;

use super::{ABot, DONE, InTheLoop, POLL, START, Setup, WAITS, id, requests_in};

const SHIP: &str = "name: ship
learning: full
stages:
    - stage: predict
      question: Where does the retry go?
    - stage: plan
      arms: [splitter]
    - gate: plan
    - stage: write
      arms: [maker]
    - stage: review
      arms: [checker]
      on_fail:
          back_to: write
          max: 1
    - stage: compare
    - stage: keep
";
const ONLY_WRITES: &str = "name: ship\nstages:\n    - stage: write\n      arms: [maker]\n";
const ONE_ARM_PER_STEP: &str = "name: ship
stages:
    - stage: plan
      arms: [splitter]
    - stage: try
      arms: [maker]
      per: step
    - stage: review
      arms: [checker]
";
const WITH_A_CHECK: &str =
    "name: ship\nstages:\n    - stage: write\n      arms: [maker]\n    - gate: check\n";
const RUNS_ITS_LOOP: &str = "    - call_tool: { name: loop_run, arguments: { task: Add a retry. }, says: The ship loop works on it. }\n";
const WAITS_FOR_IT: &str = "    - end_turn\n    - expect: session/prompt\n";
const PLANS: &str = "    - call_tool: { name: step_add, arguments: { text: Wrap the push } }\n    - handoff: { summary: One step., decisions: [], files: [] }\n    - end_turn\n";
const MAKES: &str = "    - write: { path: fix.txt, text: fixed }\n    - handoff: { summary: The retry works., decisions: [Retry only on 429.], files: [] }\n    - end_turn\n";
const HANDS_OVER: &str =
    "    - handoff: { summary: I read the diff., decisions: [], files: [] }\n    - end_turn\n";
const PASSES: &str = "    - call_tool: { name: result_set, arguments: { passed: true } }\n    - handoff: { summary: I read the diff., decisions: [], files: [] }\n    - end_turn\n";

fn text_of(prompt: &Value) -> String {
    let text = &prompt["params"]["prompt"][0]["text"];
    text.as_str().unwrap().to_string()
}

fn has_learner_events(folder: &Path) -> bool {
    let inside = fs::read_dir(folder).unwrap().map(|entry| entry.unwrap());
    inside.into_iter().any(|entry| {
        let is_a_folder = entry.file_type().unwrap().is_dir();
        entry.file_name() == "events.jsonl" || (is_a_folder && has_learner_events(&entry.path()))
    })
}

impl ABot {
    fn requests_of(&self, arm: &str, method: &str) -> Vec<Value> {
        requests_in(&self.takod.home().join(format!("{arm}.jsonl")), method)
    }

    fn until_it_works(&self, arm: &str) {
        let started = Instant::now();
        while self.requests_of(arm, "session/prompt").is_empty() {
            assert!(started.elapsed() < WAIT, "{arm} never got its part");
            thread::sleep(POLL);
        }
    }
}

#[test]
fn a_bot_runs_its_loop_and_goes_on_with_what_its_arms_hand_over() {
    let too_soon = "    - call_tool: { name: done, arguments: { report: Too soon. }, says: Your loop still works. }\n    - call_tool: { name: loop_run, arguments: { task: Another. }, says: Your loop still works. }\n";
    let cant_end = "    - call_tool: { name: done, arguments: { report: Mine. }, says: tako has no tool named done. }\n";
    let steps = format!("{START}{RUNS_ITS_LOOP}{too_soon}{WAITS_FOR_IT}{DONE}");
    let bot = ABot::with(Setup {
        steps: &steps,
        bot: "loop: ship\n",
        loop_file: SHIP,
        in_the_loop: &[
            InTheLoop {
                name: "splitter",
                fields: "output: plan",
                steps: &format!("{START}{PLANS}"),
            },
            InTheLoop {
                name: "maker",
                fields: "tools: [read, edit, run, mcp]",
                steps: &format!("{START}{cant_end}{MAKES}"),
            },
            InTheLoop {
                name: "checker",
                fields: "",
                steps: &format!("{START}{PASSES}"),
            },
        ],
        ..Setup::default()
    });

    let run = bot.run_to_its_end();

    assert_eq!(run.state, BotRunState::Done, "{:?}", run.why);
    assert_eq!(run.report.as_deref(), Some("Fixed the flaky test."));
    let prompts = bot.requests("session/prompt");
    assert_eq!(prompts.len(), 2);
    assert!(text_of(&prompts[0]).contains("You have the ship loop."));
    let handed_over = text_of(&prompts[1]);
    assert!(
        handed_over.starts_with("The ship loop is done."),
        "{handed_over}"
    );
    assert!(handed_over.contains("Retry only on 429."), "{handed_over}");
    assert!(
        handed_over.contains("<handoff from=\"checker\">"),
        "{handed_over}"
    );
    let for_the_maker = text_of(&bot.requests_of("maker", "session/prompt")[0]);
    assert!(
        for_the_maker.contains("Wrap the push"),
        "the plan went ahead: {for_the_maker}"
    );
    assert!(for_the_maker.contains("The user isn't there"));
    let folder_of = |new: &[Value]| new[0]["params"]["cwd"].clone();
    let own_folder = folder_of(&bot.requests("session/new"));
    for arm in ["splitter", "maker", "checker"] {
        let its_folder = folder_of(&bot.requests_of(arm, "session/new"));
        assert_eq!(its_folder, own_folder, "{arm}");
    }
    let branch = run.work.unwrap().branch.unwrap();
    let file = format!("{branch}:fix.txt");
    assert_eq!(git(bot.repo.path(), &["show", &file]), "fixed");
    assert!(!has_learner_events(bot.takod.home()));
}

#[test]
fn every_step_of_its_loop_works_in_the_folder_of_the_bot() {
    let add = |text: &str| {
        format!("    - call_tool: {{ name: step_add, arguments: {{ text: {text} }} }}\n")
    };
    let plans = format!("{START}{}{PLANS}", add("Test the retry"));
    let steps = format!("{START}{RUNS_ITS_LOOP}{WAITS_FOR_IT}{DONE}");
    let bot = ABot::with(Setup {
        steps: &steps,
        bot: "loop: ship\n",
        loop_file: ONE_ARM_PER_STEP,
        in_the_loop: &[
            InTheLoop {
                name: "splitter",
                fields: "output: plan",
                steps: &plans,
            },
            InTheLoop {
                name: "maker",
                fields: "tools: [read, edit, run, mcp]",
                steps: &format!("{START}{MAKES}"),
            },
            InTheLoop {
                name: "checker",
                fields: "",
                steps: &format!("{START}{HANDS_OVER}"),
            },
        ],
        ..Setup::default()
    });

    let run = bot.run_to_its_end();

    assert_eq!(run.state, BotRunState::Done, "{:?}", run.why);
    let own = bot.requests("session/new")[0]["params"]["cwd"].clone();
    let of_the_steps = bot.requests_of("maker", "session/new");
    assert_eq!(of_the_steps.len(), 2);
    assert!(of_the_steps.iter().all(|new| new["params"]["cwd"] == own));
    let for_the_checker = text_of(&bot.requests_of("checker", "session/prompt")[0]);
    assert!(!for_the_checker.contains("a worktree of its own"));
}

#[test]
fn a_bot_hears_why_its_loop_stopped() {
    let steps = format!("{START}{RUNS_ITS_LOOP}{WAITS_FOR_IT}{DONE}");
    let bot = ABot::with(Setup {
        steps: &steps,
        bot: "loop: ship\n",
        loop_file: ONLY_WRITES,
        in_the_loop: &[InTheLoop {
            name: "maker",
            fields: "",
            steps: &format!("{START}    - crash\n"),
        }],
        ..Setup::default()
    });

    let run = bot.run_to_its_end();

    assert_eq!(run.state, BotRunState::Done, "{:?}", run.why);
    let told = text_of(&bot.requests("session/prompt")[1]);
    assert!(
        told.starts_with("The ship loop stopped. maker failed"),
        "{told}"
    );
}

#[test]
fn a_bot_cant_run_a_loop_that_waits_for_you() {
    let bot = ABot::with(Setup {
        steps: &format!("{START}{DONE}"),
        bot: "loop: ship\n",
        loop_file: WITH_A_CHECK,
        in_the_loop: &[InTheLoop {
            name: "maker",
            fields: "",
            steps: START,
        }],
        ..Setup::default()
    });

    let error = rpc_error(bot.app.run_bot(&id()));

    assert!(
        error
            .message
            .contains("has a check that only you can pass, so a bot can't run it."),
        "{}",
        error.message
    );
    assert!(bot.runs().is_empty());
}

#[test]
fn stopping_a_bot_stops_its_loop() {
    let steps = format!("{START}{RUNS_ITS_LOOP}    - end_turn\n");
    let bot = ABot::with(Setup {
        steps: &steps,
        bot: "loop: ship\n",
        loop_file: ONLY_WRITES,
        in_the_loop: &[InTheLoop {
            name: "maker",
            fields: "",
            steps: &format!("{START}{WAITS}"),
        }],
        ..Setup::default()
    });
    bot.app.run_bot(&id()).unwrap();
    bot.until_it_works("maker");

    bot.app.stop_bot(&id()).unwrap();

    let run = bot.runs().remove(0);
    assert_eq!(run.state, BotRunState::Stopped);
    assert!(run.problems.is_empty(), "{:?}", run.problems);
    let status = bot.app.status().unwrap();
    assert_eq!((status.bots, status.arms), (0, 0));
}
