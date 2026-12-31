use std::fs;
use std::path::PathBuf;

use serde_json::json;
use tako_integration::loops::{Actor, LoopTest, call, turn, two_steps, verdict};
use tako_protocol::task::StepState;

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");
const REVIEWED: &str = "name: ship\nstages:\n    - stage: write\n      arms: [maker]\n    - stage: review\n      arms: [judge, dba]\n    - stage: site\n      arms: [designer]\n";
const JUDGED: &str = "name: ship\nstages:\n    - stage: write\n      arms: [maker]\n    - stage: review\n      arms: [judge]\n";
const TRIED: &str = "name: ship\nstages:\n    - stage: plan\n      arms: [planner]\n    - stage: try\n      arms: [prober]\n      per: step\n    - stage: write\n      arms: [maker]\n";

fn actor<'a>(name: &'a str, fields: &'a str, turns: &'a str) -> Actor<'a> {
    Actor {
        name,
        fields,
        turns,
    }
}

fn write(path: &str, text: &str) -> String {
    format!("    - write: {{ path: {path}, text: {} }}\n", json!(text))
}

fn worktree_of(test: &LoopTest, agent: &str) -> Vec<PathBuf> {
    let got = test.arms.app.get_session(&test.arms.session).unwrap();
    let own = got.arms.into_iter().filter(|arm| arm.agent == agent);
    own.map(|arm| arm.worktree.expect("the arm has no worktree"))
        .collect()
}

#[test]
fn the_next_arms_get_the_diff_and_only_those_whose_files_changed_run() {
    let writes = write("README.md", "# api v2\n")
        + &write("schema.sql", "create table a;\n")
        + &write(".env", "PASSWORD=example\n");
    let maker = turn(&writes, "Wrote it.");
    let reads = turn("", "Read it.");
    let test = LoopTest::start(
        FAKE_AGENT,
        REVIEWED,
        &[
            actor("maker", "tools: [read, edit]", &maker),
            actor("judge", "tools: [read]", &reads),
            actor("dba", "tools: [read]\nwhen: { changes: ['*.sql'] }", &reads),
            actor(
                "designer",
                "tools: [read]\nwhen: { changes: ['site/**'] }",
                &reads,
            ),
        ],
    );

    test.until_run_has("is: done");

    let file = ".tako/handoffs/changes.diff";
    assert!(!test.prompts("maker")[0].contains(file));
    assert!(test.prompts("judge")[0].contains(&format!("The diff of this task is in `{file}`.")));
    assert_eq!(test.prompts("dba").len(), 1);
    assert!(test.prompts("designer").is_empty());
    let worktree = worktree_of(&test, "judge").remove(0);
    let diff = fs::read_to_string(worktree.join(file)).unwrap();
    assert!(
        diff.contains("+# api v2") && diff.contains("+create table a;"),
        "{diff}"
    );
    assert!(diff.contains(".env: tako left this file out"), "{diff}");
    assert!(!diff.contains("PASSWORD"), "{diff}");
}

#[test]
fn only_an_arm_that_edits_says_how_to_read_the_change() {
    let story = "why: The server went away.\nmain: [client.rs]\nside_effects: [README.md]\n";
    let writes = write("README.md", "# api v2\n")
        + &write("client.rs", "fn retry() {}\n")
        + &write(".tako/handoffs/story.yaml", story);
    let test = LoopTest::start(
        FAKE_AGENT,
        JUDGED,
        &[
            actor("maker", "tools: [read, edit]", &turn(&writes, "Wrote it.")),
            actor("judge", "tools: [read]", &turn("", "Read it.")),
        ],
    );

    test.until_run_has("is: done");

    let asks = "write `.tako/handoffs/story.yaml`";
    assert!(test.prompts("maker")[0].contains(asks));
    assert!(!test.prompts("judge")[0].contains(asks));
    let told = test.arms.app.diff_story(&test.arms.session).unwrap();
    assert_eq!(told.why[0].text, "The server went away.");
    assert_eq!(told.main[0].paths, ["client.rs"]);
}

#[test]
fn an_arm_that_replaces_another_runs_in_its_place() {
    let test = LoopTest::start(
        FAKE_AGENT,
        JUDGED,
        &[
            actor("maker", "tools: [read, edit]", &turn("", "Wrote it.")),
            actor("judge", "tools: [read]", &turn("", "Read it.")),
            actor(
                "sql-judge",
                "tools: [read]\nreplaces: judge",
                &turn("", "Read it."),
            ),
        ],
    );

    test.until_run_has("is: done");

    assert!(test.prompts("judge").is_empty());
    assert_eq!(test.prompts("sql-judge").len(), 1);
}

#[test]
fn per_step_tries_each_step_in_its_own_worktree() {
    let changes = write("idea.md", "It works.\n") + &write(".env", "PASSWORD=example\n");
    let tries = turn(&changes, "It holds.");
    let test = LoopTest::start(
        FAKE_AGENT,
        TRIED,
        &[
            actor("planner", "tools: [read]\noutput: plan", &two_steps()),
            actor("prober", "tools: [read, edit]", &tries),
            actor("maker", "tools: [read, edit]", &turn("", "Fixed it.")),
        ],
    );

    test.until_run_has("is: done");

    let tried = test.prompts("prober");
    assert_eq!(tried.len(), 2);
    let has = |step: &str| tried.iter().any(|prompt| prompt.contains(step));
    assert!(has("Wrap push in a retry") && has("Test the retry"));
    let own = worktree_of(&test, "prober");
    let shared = worktree_of(&test, "maker").remove(0);
    assert!(own[0] != own[1] && !own.contains(&shared));
    assert!(own.iter().all(|worktree| worktree.join("idea.md").exists()));
    assert!(!shared.join("idea.md").exists());
    assert_eq!(test.step_states(), [StepState::Done; 2]);

    let told = test.prompts("maker").remove(0);
    let got = test.arms.app.get_session(&test.arms.session).unwrap();
    let probers = got.arms.iter().filter(|arm| arm.agent == "prober");
    for prober in probers {
        let file = format!(".tako/handoffs/{}.diff", prober.arm.0);
        assert!(told.contains(&format!("- `{file}`: ")), "{told}");
        let diff = fs::read_to_string(shared.join(file)).unwrap();
        assert!(diff.contains("+It works."), "{diff}");
        assert!(diff.contains(".env: tako left this file out"), "{diff}");
        assert!(!diff.contains("PASSWORD"), "{diff}");
    }
}

fn plans(steps: usize) -> String {
    let add = |number| {
        let text = format!("Idea {number}");
        call("step_add", json!({ "text": text, "size": "small" }))
    };
    turn(&(1..=steps).map(add).collect::<String>(), "The ideas.")
}

fn tries_ideas(loop_file: &str, ideas: usize, prober: &str, maker: &str) -> LoopTest {
    LoopTest::start(
        FAKE_AGENT,
        loop_file,
        &[
            actor("planner", "tools: [read]\noutput: plan", &plans(ideas)),
            actor("prober", "tools: [read, edit]", prober),
            actor("maker", "tools: [read, edit]", maker),
        ],
    )
}

fn until_probers_have(test: &LoopTest, prompts: usize) {
    test.until_task(|_| test.prompts("prober").len() >= prompts);
}

const HANGS: &str = "    - expect: session/prompt\n    - wait_for_cancel\n";

#[test]
fn four_steps_run_at_once_and_the_next_starts_when_one_ends() {
    let test = tries_ideas(TRIED, 5, HANGS, &turn("", "Fixed it."));
    until_probers_have(&test, 4);
    let [running @ .., last] = &test.step_states()[..] else {
        panic!("the plan has no steps");
    };
    assert_eq!(running, [StepState::Running; 4]);
    assert_eq!(*last, StepState::Waiting);

    test.arms.app.stop_arm(&test.arm_of("prober")).unwrap();

    until_probers_have(&test, 5);
    assert!(test.prompts("prober")[4].contains("Idea 5"));
    assert!(test.prompts("maker").is_empty());
}

#[test]
fn every_step_gets_its_turn_before_the_next_stage() {
    let tries = turn("", "It holds.");
    let test = tries_ideas(TRIED, 6, &tries, &turn("", "Fixed it."));

    test.until_run_has("is: done");

    assert_eq!(test.prompts("prober").len(), 6);
    assert_eq!(test.prompts("maker").len(), 1);
    assert_eq!(test.step_states(), [StepState::Done; 6]);
}

#[test]
fn stopping_the_session_starts_no_waiting_step() {
    let test = tries_ideas(TRIED, 6, HANGS, &turn("", "Fixed it."));
    until_probers_have(&test, 4);

    test.arms.app.stop_session(&test.arms.session).unwrap();

    test.until_run_has("kind: by_you");
    assert_eq!(test.prompts("prober").len(), 4);
}

#[test]
fn work_that_comes_back_to_the_steps_waits_for_room_too() {
    let sent_back = "name: ship\nstages:\n    - stage: plan\n      arms: [planner]\n    - stage: try\n      arms: [prober]\n      per: step\n    - stage: judge\n      arms: [maker]\n      on_fail:\n          back_to: try\n          max: 1\n";
    let tries = turn("", "It holds.") + &turn("", "It holds now.");
    let judge = verdict(false, "No test proves it.") + &verdict(true, "");
    let test = tries_ideas(sent_back, 5, &tries, &judge);

    test.until_run_has("is: done");

    let prompts = test.prompts("prober");
    let again = prompts
        .iter()
        .filter(|text| text.contains("No test proves it."));
    assert_eq!((prompts.len(), again.count()), (10, 5));
    assert_eq!(test.prompts("maker").len(), 2);
}

#[test]
fn an_arm_with_no_part_in_the_plan_cant_call_the_loops_tools() {
    let refused = |name: &str, arguments| {
        call(name, arguments).replace(" }\n", ", says: \"This tool isn't for your part\" }\n")
    };
    let maker = refused("step_add", json!({ "text": "One more" }))
        + &refused("result_set", json!({ "passed": true }));
    let maker = turn(&maker, "Done.");
    let alone = "name: ship\nstages:\n    - stage: write\n      arms: [maker]\n";
    let test = LoopTest::start(
        FAKE_AGENT,
        alone,
        &[actor("maker", "tools: [read, edit]", &maker)],
    );

    test.until_run_has("is: done");

    assert!(test.task().plan.unwrap().steps.is_empty());
}

#[test]
fn arms_that_only_read_work_at_the_same_time() {
    let hangs = "    - expect: session/prompt\n    - wait_for_cancel\n";
    let both = "name: ship\nstages:\n    - stage: read\n      arms: [reader, researcher]\n";
    let test = LoopTest::start(
        FAKE_AGENT,
        both,
        &[
            actor("reader", "tools: [read]", hangs),
            actor("researcher", "tools: [read, fetch]", hangs),
        ],
    );

    test.until_prompted("reader");
    test.until_prompted("researcher");
}
