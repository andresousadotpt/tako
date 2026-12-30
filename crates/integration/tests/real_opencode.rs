use serde_json::{Value, json};
use tako_integration::chat_model::ChatModel;
use tako_integration::your_agent::{Outcome, YourAgent};

const BLOCKED: &str = "Blocked by configuration policy";

fn run(settings: &str, calls: &[(&str, Value)]) -> Outcome {
    let model = ChatModel::start();
    let config = json!({
        "update": "disable",
        "model": "fake/fake",
        "providers": { "fake": {
            "package": "@opencode/ai/providers/openai-compatible",
            "settings": { "baseURL": model.url(), "apiKey": "none" },
            "models": { "fake": { "name": "Fake" } },
        } },
    });
    let opencode = YourAgent {
        name: "opencode",
        command: "opencode",
        env: Vec::new(),
        files: vec![(".config/opencode/opencode.json", config.to_string())],
        profile: None,
    };
    opencode.run(&model, settings, calls)
}

fn write(file: &str) -> (&'static str, Value) {
    ("write", json!({ "path": file, "content": "x" }))
}

fn shell(command: &str) -> (&'static str, Value) {
    ("shell", json!({ "command": command, "description": "x" }))
}

fn read(file: &str) -> (&'static str, Value) {
    ("read", json!({ "path": file }))
}

#[test]
#[ignore = "needs OpenCode installed: run `make test-opencode`"]
fn accept_edits_edits_files_and_your_rules_answer_the_rest() {
    let settings = "permission_mode: accept_edits\npermissions:\n    allow:\n        - run(touch allowed.txt)\n    deny:\n        - read(README.md)\n";
    let ended = run(
        settings,
        &[
            write("note.txt"),
            shell("touch allowed.txt"),
            read("README.md"),
        ],
    );
    assert!(ended.asked.is_empty(), "{:?}", ended.asked);
    assert!(ended.has("note.txt"), "{:?}", ended.results);
    assert!(ended.has("allowed.txt"), "{:?}", ended.results);
    assert!(ended.results[2].contains(BLOCKED), "{:?}", ended.results);
}

#[test]
#[ignore = "needs OpenCode installed: run `make test-opencode`"]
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
#[ignore = "needs OpenCode installed: run `make test-opencode`"]
fn read_only_changes_nothing() {
    let ended = run(
        "permission_mode: read_only\n",
        &[
            write("note.txt"),
            shell("touch made.txt"),
            read("README.md"),
        ],
    );
    assert!(ended.asked.is_empty(), "{:?}", ended.asked);
    assert!(!ended.has("note.txt") && !ended.has("made.txt"));
    assert!(ended.results[2].contains("# api"), "{:?}", ended.results);
}

#[test]
#[ignore = "needs OpenCode installed: run `make test-opencode`"]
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
        assert!(refused.contains(BLOCKED), "{:?}", ended.results);
    }
}
