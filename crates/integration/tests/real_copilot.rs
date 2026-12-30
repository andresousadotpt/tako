use serde_json::{Value, json};
use tako_integration::chat_model::ChatModel;
use tako_integration::your_agent::{Outcome, YourAgent};

const DENIED: &str = "denied due to the following rules";
const TWO_RULES: &str = "permissions:\n    allow:\n        - run(touch allowed.txt)\n    deny:\n        - edit(prices.ts)\n        - read(README.md)\n";

fn run(settings: &str, calls: &[(&str, Value)]) -> Outcome {
    let model = ChatModel::start();
    let agent = YourAgent {
        name: "github-copilot",
        command: "copilot",
        env: vec![
            ("COPILOT_OFFLINE", "true".to_string()),
            ("COPILOT_PROVIDER_BASE_URL", model.url().to_string()),
            ("COPILOT_MODEL", "gpt-4.1".to_string()),
        ],
        files: Vec::new(),
        profile: None,
    };
    agent.run(&model, settings, calls)
}

fn write(file: &str) -> (&'static str, Value) {
    ("create", json!({ "path": file, "file_text": "x" }))
}

fn shell(command: &str) -> (&'static str, Value) {
    ("bash", json!({ "command": command, "description": "x" }))
}

fn read(file: &str) -> (&'static str, Value) {
    ("view", json!({ "path": file }))
}

#[test]
#[ignore = "needs GitHub Copilot CLI installed: run `make test-copilot`"]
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
#[ignore = "needs GitHub Copilot CLI installed: run `make test-copilot`"]
fn accept_edits_never_edits_a_file_you_deny() {
    let settings = format!("permission_mode: accept_edits\n{TWO_RULES}");
    let ended = run(&settings, &[write("prices.ts")]);
    assert!(ended.asked.is_empty(), "{:?}", ended.asked);
    assert!(!ended.has("prices.ts"));
}

#[test]
#[ignore = "needs GitHub Copilot CLI installed: run `make test-copilot`"]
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
#[ignore = "needs GitHub Copilot CLI installed: run `make test-copilot`"]
fn read_only_changes_nothing() {
    for change in [write("note.txt"), shell("touch note.txt")] {
        let ended = run("permission_mode: read_only\n", &[change]);
        assert!(ended.asked.is_empty(), "{:?}", ended.asked);
        assert!(!ended.has("note.txt"));
    }
}

#[test]
#[ignore = "needs GitHub Copilot CLI installed: run `make test-copilot`"]
fn full_access_asks_nothing_and_still_cant_push() {
    let ended = run(
        "permission_mode: full_access\n",
        &[
            shell("touch made.txt"),
            shell("git push origin HEAD"),
            shell("git -C . push"),
        ],
    );
    assert!(ended.asked.is_empty(), "{:?}", ended.asked);
    assert!(ended.has("made.txt"));
    for refused in &ended.results[1..] {
        assert!(refused.contains(DENIED), "{:?}", ended.results);
    }
}
