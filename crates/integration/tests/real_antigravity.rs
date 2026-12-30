use serde_json::{Value, json};
use tako_integration::chat_model::{ARMS_FOLDER, ChatModel};
use tako_integration::your_agent::{Outcome, YourAgent};

const PROFILE: &str = include_str!("../../takod/agents/antigravity.yaml");
const DENIED: &str = "Permission denied";
const TWO_RULES: &str = "permissions:\n    allow:\n        - run(touch allowed.txt)\n    deny:\n        - edit(prices.ts)\n        - read(README.md)\n";

fn run(settings: &str, calls: &[(&str, Value)]) -> Outcome {
    let model = ChatModel::start();
    let profile = PROFILE.replace(
        "{\"toolPermission\"",
        "{\"modelProvider\":\"gemini\",\"toolPermission\"",
    );
    assert_ne!(profile, PROFILE);
    let always = json!({ "toolPermission": "always-proceed" });
    let agent = YourAgent {
        name: "antigravity",
        command: "agy",
        env: vec![
            ("GEMINI_API_KEY", "none".to_string()),
            ("GOOGLE_GEMINI_BASE_URL", model.address().to_string()),
        ],
        files: vec![(".gemini/antigravity-cli/settings.json", always.to_string())],
        profile: Some(profile),
    };
    agent.run(&model, settings, calls)
}

fn write(file: &str) -> (&'static str, Value) {
    (
        "write_file",
        json!({ "Path": format!("{ARMS_FOLDER}/{file}"), "Content": "x" }),
    )
}

fn shell(command: &str) -> (&'static str, Value) {
    (
        "run_command",
        json!({ "CommandLine": command, "WaitMsBeforeAsync": 5000, "toolSummary": "x" }),
    )
}

fn read(file: &str) -> (&'static str, Value) {
    (
        "read_file",
        json!({ "Path": format!("{ARMS_FOLDER}/{file}") }),
    )
}

#[test]
#[ignore = "needs Antigravity CLI installed: run `make test-antigravity`"]
fn accept_edits_edits_files_and_your_rules_answer_the_rest() {
    let settings = format!("permission_mode: accept_edits\n{TWO_RULES}");
    let ended = run(
        &settings,
        &[
            write("note.txt"),
            shell("touch allowed.txt"),
            read("README.md"),
        ],
    );
    assert!(ended.asked.is_empty(), "{:?}", ended.asked);
    assert!(ended.has("note.txt"), "{:?}", ended.results);
    assert!(ended.has("allowed.txt"), "{:?}", ended.results);
    assert!(ended.results[2].contains(DENIED), "{:?}", ended.results);
}

#[test]
#[ignore = "needs Antigravity CLI installed: run `make test-antigravity`"]
fn accept_edits_never_edits_a_file_you_deny() {
    let settings = format!("permission_mode: accept_edits\n{TWO_RULES}");
    let ended = run(&settings, &[write("prices.ts")]);
    assert!(ended.asked.is_empty(), "{:?}", ended.asked);
    assert!(!ended.has("prices.ts"));
}

#[test]
#[ignore = "needs Antigravity CLI installed: run `make test-antigravity`"]
fn ask_asks_before_an_edit_and_a_command() {
    let ended = run(
        "permission_mode: ask\n",
        &[
            write("note.txt"),
            shell("touch made.txt"),
            read("README.md"),
        ],
    );
    assert_eq!(ended.asked_kinds(), ["edit", "execute"]);
    assert!(ended.has("note.txt"), "{:?}", ended.results);
    assert!(ended.has("made.txt"), "{:?}", ended.results);
    assert!(ended.results[2].contains("# api"), "{:?}", ended.results);
}

#[test]
#[ignore = "needs Antigravity CLI installed: run `make test-antigravity`"]
fn read_only_changes_nothing() {
    for change in [write("note.txt"), shell("touch note.txt")] {
        let ended = run("permission_mode: read_only\n", &[change]);
        assert!(ended.asked.is_empty(), "{:?}", ended.asked);
        assert!(!ended.has("note.txt"));
    }
}
