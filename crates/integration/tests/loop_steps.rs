use serde_json::json;
use tako_integration::arms::rpc_error;
use tako_integration::loops::{Actor, LoopTest, TASK, call, turn, two_steps, verdict};
use tako_protocol::arm::ArmTurnEnded;
use tako_protocol::method;
use tako_protocol::task::{
    LoopRun, LoopRunState, LoopStopped, Plan, PlanChange, PlanState, RunStageState, StepState, Task,
};
use tako_redact::REDACTED;
use tako_testkit::sample;

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");
const SHIP: &str = "name: ship\nstages:\n    - stage: plan\n      arms: [planner]\n    - gate: plan\n    - stage: write\n      arms: [maker]\n    - stage: review\n      arms: [judge]\n      on_fail:\n          back_to: write\n          max: 1\n";
const FAILS: &str =
    "    - expect: session/prompt\n    - error: { code: -32603, message: The model is down }\n";
const HANGS: &str = "    - expect: session/prompt\n    - wait_for_cancel\n";

fn start(planner: &str, maker: &str, judge: &str) -> LoopTest {
    let actor = |name, fields, turns| Actor {
        name,
        fields,
        turns,
    };
    let actors = [
        actor("planner", "tools: [read]\noutput: plan", planner),
        actor("maker", "tools: [read, edit]", maker),
        actor("judge", "tools: [read]", judge),
    ];
    LoopTest::start(FAKE_AGENT, SHIP, &actors)
}

#[test]
fn a_loop_plans_works_each_step_and_fixes_what_the_review_found() {
    let maker = turn("", "Wrapped it.") + &turn("", "Tested it.") + &turn("", "Added a limit.");
    let judge = verdict(false, "The retry has no limit.") + &verdict(true, "");
    let ship = start(&two_steps(), &maker, &judge);

    ship.until_run_has("waits_for_go");
    let plan = ship.task().plan.unwrap();
    assert_eq!(plan.state, PlanState::Waiting);
    assert_eq!(plan.by.unwrap().name, "planner");
    assert_eq!(ship.step_states(), [StepState::Waiting; 2]);
    assert!(ship.prompts("maker").is_empty());
    let too_early = ship
        .arms
        .app
        .go_on(&ship.arms.session, &ship.task().task, None);
    assert_eq!(rpc_error(too_early).message, "Press Go on the plan first.");

    ship.press_go();
    ship.until_run_has("is: done");

    assert_eq!(ship.step_states(), [StepState::Done; 2]);
    assert_eq!(ship.task().plan.unwrap().state, PlanState::Approved);
    let made = ship.prompts("maker");
    assert_eq!(made.len(), 3);
    assert!(made[0].contains("Wrap push in a retry") && made[0].contains(TASK));
    assert!(made[1].contains("Test the retry") && !made[1].contains(TASK));
    assert!(made[2].contains("The retry has no limit."));
    let judged = ship.prompts("judge");
    assert_eq!(judged.len(), 2);
    assert!(judged[0].contains("Wrapped it.") && judged[0].contains("Tested it."));
    assert!(judged[1].contains("Added a limit."));
}

#[test]
fn a_loop_stops_when_the_review_says_no_too_often_and_you_can_go_on() {
    let maker = turn("", "One.") + &turn("", "Two.") + &turn("", "Three.");
    let judge = verdict(false, "No limit.") + &verdict(false, "Still no limit.");
    let ship = start(&two_steps(), &maker, &judge);
    ship.press_go();

    ship.until_run_has("said_no_too_often");
    let has_stopped = |task: &Task| task.run.as_ref().is_some_and(LoopRun::waits_for_you);
    let run = ship.until_task(has_stopped).run.unwrap();
    let why = LoopStopped::SaidNoTooOften {
        name: "judge".to_string(),
        times: 2,
        why: "Still no limit.".to_string(),
        back_to: Some("maker".to_string()),
    };
    assert_eq!(run.state, LoopRunState::Stopped { why });
    let stages: Vec<_> = run
        .stages
        .iter()
        .map(|own| (own.name.as_str(), own.state))
        .collect();
    let done = |name| (name, RunStageState::Done);
    assert_eq!(
        stages,
        [
            done("Plan"),
            done("You"),
            done("Write"),
            ("Review", RunStageState::Now)
        ]
    );
    assert!(ship.run_file().contains("Still no limit."));

    ship.go_on();
    ship.until_run_has("is: done");
}

#[test]
fn a_plan_with_no_steps_doesnt_wait_for_go() {
    let ship = start(&turn("", "Nothing to do."), "", "");

    ship.until_run_has("waits_for_go");

    assert_eq!(ship.task().plan.unwrap().state, PlanState::Stopped);
}

#[test]
fn an_arm_that_fails_stops_the_loop_until_it_starts_again() {
    let maker = format!("{FAILS}{}{}", turn("", "One."), turn("", "Two."));
    let ship = start(&two_steps(), &maker, &verdict(true, ""));
    ship.press_go();

    ship.until_run_has("arm_failed");
    assert!(ship.prompts("judge").is_empty());

    ship.go_on();
    ship.until_run_has("is: done");
    assert_eq!(ship.step_states(), [StepState::Done; 2]);
}

#[test]
fn an_arm_you_stop_stops_the_loop_until_you_write_to_it() {
    let maker = format!("{HANGS}{}{}", turn("", "One."), turn("", "Two."));
    let ship = start(&two_steps(), &maker, &verdict(true, ""));
    ship.press_go();
    ship.until_prompted("maker");

    let maker = ship.arm_of("maker");
    ship.arms.app.cancel_arm(&maker).unwrap();
    ship.until_run_has("by_you");

    ship.arms
        .app
        .prompt_arm(&maker, "Use a limit of 3.")
        .unwrap();
    ship.until_run_has("is: done");
    assert_eq!(ship.prompts("maker")[1], "Use a limit of 3.");
    assert_eq!(ship.step_states(), [StepState::Done; 2]);
}

#[test]
fn a_loop_that_a_restart_cut_off_waits_for_you_and_goes_on() {
    let ship = start(&two_steps(), "", &verdict(true, ""));
    ship.until_run_has("waits_for_go");
    ship.set_turns("maker", HANGS);
    ship.press_go();
    ship.until_prompted("maker");
    let maker = turn("", "One.") + &turn("", "Two.");
    let ship = ship.restart_takod("maker", &maker);

    ship.until_run_has("takod_crashed");
    ship.go_on();
    ship.until_run_has("is: done");
    assert_eq!(ship.step_states(), [StepState::Done; 2]);
}

#[test]
fn no_arm_adds_a_step_after_you_press_go() {
    let late = call("step_add", json!({ "text": "Delete the old client" }));
    let late = late.replace(" }\n", ", says: \"plan\" }\n");
    let planner = two_steps() + &turn(&late, "One more.");
    let ship = start(&planner, HANGS, "");
    ship.press_go();
    ship.until_prompted("maker");

    let planner = ship.arm_of("planner");
    ship.arms.app.prompt_arm(&planner, "Add one more").unwrap();
    for _ in ["the plan", "one more step"] {
        ship.arms
            .next_of::<ArmTurnEnded>(method::ARM_TURN_ENDED, &planner);
    }
    assert_eq!(ship.prompts("planner").len(), 2);

    assert_eq!(ship.step_states().len(), 2);
}

#[test]
fn the_run_file_hides_secrets() {
    let secret = sample::github_token();
    let judge = verdict(false, &format!("Remove {secret}."));
    let maker = turn("", &format!("Used {secret}.")) + &turn("", "Two.") + HANGS;
    let ship = start(&two_steps(), &maker, &judge);
    ship.press_go();
    ship.until_run_has("review: 1");

    let file = ship.run_file();
    assert!(!file.contains(&secret), "{file}");
    assert!(file.contains(REDACTED));
}

#[test]
fn work_that_was_sent_back_says_who_sent_it_and_why() {
    let maker = turn("", "One.") + &turn("", "Two.") + HANGS;
    let ship = start(&two_steps(), &maker, &verdict(false, "No limit."));
    ship.press_go();

    let is_back = |task: &Task| task.run.as_ref().is_some_and(|run| run.sent_back.is_some());
    let run = ship.until_task(is_back).run.unwrap();
    let back = run.sent_back.expect("nothing was sent back");
    assert_eq!(
        (back.from, back.to, back.round, back.most_rounds),
        (3, 2, 1, 1)
    );
    assert_eq!(
        (back.name.as_str(), back.why.as_str()),
        ("judge", "No limit.")
    );
    assert_eq!(run.stages[2].state, RunStageState::Now);
}

#[test]
fn an_arm_that_cant_run_git_reads_the_history_with_takos_tool() {
    let history = |path: &str, says: &str| {
        let arguments = json!({ "path": path });
        format!("    - call_tool: {{ name: history, arguments: {arguments}, says: {says:?} }}\n")
    };
    let reads = history(".", "Who changed it most")
        + &history("README.md", "Newest commits:")
        + &history("..", ".. isn't in your repo.");
    let ship = start(&turn(&reads, "I read the history."), "", "");

    ship.until_run_has("waits_for_go");
    assert!(ship.run_file().contains("I read the history."));
}

const WAITS: &str = "name: ship\nstages:\n    - stage: write\n      arms: [maker]\n    - gate: check\n      text: Write a summary.\n    - stage: review\n      arms: [judge]\n    - gate: check\n";

#[test]
fn what_you_write_at_a_gate_goes_to_the_arms_of_the_next_stage() {
    let turns = turn("", "One.");
    let actors = [
        Actor {
            name: "maker",
            fields: "tools: [read, edit]",
            turns: &turns,
        },
        Actor {
            name: "judge",
            fields: "tools: [read]",
            turns: &turns,
        },
    ];
    let ship = LoopTest::start(FAKE_AGENT, WAITS, &actors);
    let say = |words: &str| {
        let task = ship.task().task;
        let app = &ship.arms.app;
        app.go_on(&ship.arms.session, &task, Some(words.to_string()))
    };
    let waits_for = |arms: &[&str]| {
        let task = ship.until_task(|task| {
            let run = task.run.as_ref();
            run.is_some_and(|run| match &run.state {
                LoopRunState::WaitsForYou { write_to, .. } => write_to == arms,
                _ => false,
            })
        });
        task.run.unwrap()
    };

    assert!(waits_for(&["judge"]).your_words.is_empty());
    say(" A full node splits in two. \n").unwrap();
    let run = waits_for(&[]);

    let judged = ship.prompts("judge").remove(0);
    assert!(
        judged.contains("They wrote this:\n\nA full node splits in two."),
        "{judged}"
    );
    assert_eq!(run.your_words.len(), 1);
    assert_eq!(run.your_words[0].to, ["judge"]);
    assert_eq!(run.your_words[0].text, "A full node splits in two.");

    let refused = rpc_error(say("Is anybody there?"));
    assert!(
        refused.message.starts_with("No arm comes next"),
        "{}",
        refused.message
    );
    say("").unwrap();
    ship.until_run_has("is: done");
}

#[test]
fn you_can_talk_to_an_arm_while_the_gate_after_it_waits() {
    let maker = turn("", "What did you see?") + &turn("", "The count is wrong. Go fix it.");
    let judge = turn("", "Fixed.");
    let actors = [
        Actor {
            name: "maker",
            fields: "tools: [read]",
            turns: &maker,
        },
        Actor {
            name: "judge",
            fields: "tools: [read]",
            turns: &judge,
        },
    ];
    let ship = LoopTest::start(FAKE_AGENT, WAITS, &actors);
    ship.until_run_has("waits_for_you");
    let task = ship.task();
    let maker = task.run.unwrap().stages[0].arms[0].arm.clone();

    let turn_ends = || -> ArmTurnEnded { ship.arms.next_of(method::ARM_TURN_ENDED, &maker) };
    turn_ends();
    ship.arms.app.prompt_arm(&maker, "It ran 4 times.").unwrap();
    turn_ends();
    assert!(ship.prompts("maker")[1].contains("It ran 4 times."));
    let run = ship.task().run.unwrap();
    assert!(matches!(run.state, LoopRunState::WaitsForYou { .. }));
    assert!(ship.prompts("judge").is_empty());

    let app = &ship.arms.app;
    app.go_on(&ship.arms.session, &task.task, None).unwrap();
    ship.until_task(|task| !ship.prompts("judge").is_empty() && task.run.is_some());
    let judged = ship.prompts("judge").remove(0);
    assert!(judged.contains("The count is wrong."), "{judged}");
}

fn change(ship: &LoopTest, change: PlanChange) {
    let task = ship.task().task;
    let app = &ship.arms.app;
    app.change_plan(&ship.arms.session, &task, &change).unwrap();
}

fn plan_that_has(ship: &LoopTest, state: PlanState) -> Plan {
    let is_so = |task: &Task| task.plan.as_ref().is_some_and(|plan| plan.state == state);
    ship.until_task(is_so).plan.unwrap()
}

fn texts(plan: &Plan) -> Vec<&str> {
    plan.steps.iter().map(|step| step.text.as_str()).collect()
}

fn one_step_then_fails() -> String {
    let step = call(
        "step_add",
        json!({ "text": "Half a plan", "size": "small" }),
    );
    format!(
        "    - expect: session/prompt\n{step}    - error: {{ code: -32603, message: The model is down }}\n"
    )
}

#[test]
fn a_new_planner_replaces_the_steps_of_the_one_that_failed() {
    let ship = start(
        &one_step_then_fails(),
        &(turn("", "One.") + &turn("", "Two.")),
        &verdict(true, ""),
    );
    let stopped = plan_that_has(&ship, PlanState::Stopped);
    assert_eq!(texts(&stopped), ["Half a plan"]);
    ship.until_run_has("arm_failed");

    ship.set_turns("planner", &two_steps());
    change(&ship, PlanChange::TryAgain);

    let plan = plan_that_has(&ship, PlanState::Waiting);
    assert_eq!(texts(&plan), ["Wrap push in a retry", "Test the retry"]);
    assert_ne!(plan.by.unwrap().arm, stopped.by.unwrap().arm);
    ship.press_go();
    ship.until_run_has("is: done");
}

#[test]
fn a_planner_that_fails_again_leaves_the_old_steps() {
    let ship = start(&one_step_then_fails(), "", "");
    plan_that_has(&ship, PlanState::Stopped);
    ship.until_run_has("arm_failed");

    ship.set_turns("planner", FAILS);
    change(&ship, PlanChange::TryAgain);

    ship.until_task(|_| ship.prompts("planner").len() == 2);
    let plan = plan_that_has(&ship, PlanState::Stopped);
    assert_eq!(texts(&plan), ["Half a plan"]);
}

#[test]
fn a_planner_that_fails_before_its_first_step_stops_the_plan() {
    let ship = start(FAILS, &turn("", "Did it."), &verdict(true, ""));
    assert!(plan_that_has(&ship, PlanState::Stopped).steps.is_empty());

    let step = PlanChange::Add {
        text: "Wrap push".to_string(),
        repo: None,
        after: None,
    };
    change(&ship, step);
    ship.press_go();

    ship.until_run_has("is: done");
    assert_eq!(ship.step_states(), [StepState::Done]);
}

#[test]
fn go_starts_the_loop_with_the_steps_of_a_planner_that_failed() {
    let ship = start(
        &one_step_then_fails(),
        &turn("", "Did it."),
        &verdict(true, ""),
    );
    plan_that_has(&ship, PlanState::Stopped);
    ship.until_run_has("arm_failed");

    change(&ship, PlanChange::UseSteps);
    ship.press_go();

    ship.until_run_has("is: done");
    assert_eq!(ship.step_states(), [StepState::Done]);
    assert_eq!(ship.prompts("planner").len(), 1);
}
