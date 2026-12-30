use std::fs::{self, Permissions};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use tako_integration::TestTakod;
use tako_integration::arms::{Arms, arm_of, params};
use tako_integration::chat_model::{ChatModel, prompt_with};
use tako_integration::git::repo_with_readme;
use tako_integration::your_programs::on_your_path;
use tako_protocol::arm::ArmStarted;
use tako_protocol::method;
use tako_protocol::permission::PermissionAsked;
use tako_testkit::TempHome;

const BLOCKED: &str = "Blocked by configuration policy";
const SHELL_AND_TOOLS: &str = "/usr/bin:/bin:/usr/sbin:/sbin";

struct Outcome {
    folder: PathBuf,
    asked: Vec<PermissionAsked>,
    results: Vec<String>,
    _arms: Arms,
}

impl Outcome {
    fn has(&self, file: &str) -> bool {
        self.folder.join(file).exists()
    }
}

fn opencode_with_a_home_of_its_own(home: &Path, model: &ChatModel) -> PathBuf {
    let config = json!({
        "update": "disable",
        "model": "fake/fake",
        "providers": { "fake": {
            "package": "@opencode/ai/providers/openai-compatible",
            "settings": { "baseURL": model.url(), "apiKey": "none" },
            "models": { "fake": { "name": "Fake" } },
        } },
    });
    let folder = home.join(".config/opencode");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("opencode.json"), config.to_string()).unwrap();
    let bin = home.join("bin");
    fs::create_dir_all(&bin).unwrap();
    let program = bin.join("opencode");
    let real = on_your_path("opencode");
    let text = format!(
        "#!/bin/sh\nexport HOME='{}'\nexec '{}' \"$@\"\n",
        home.display(),
        real.display()
    );
    fs::write(&program, text).unwrap();
    fs::set_permissions(&program, Permissions::from_mode(0o755)).unwrap();
    bin
}

fn run(settings: &str, calls: &[(&str, Value)]) -> Outcome {
    let model = ChatModel::start();
    let your_home = tempfile::tempdir().unwrap();
    let bin = opencode_with_a_home_of_its_own(your_home.path(), &model);
    let home = TempHome::new();
    fs::write(home.path().join("settings.yaml"), settings).unwrap();
    let takod = TestTakod::start_in(home, |config| {
        config.agent_env.launch_path = format!("{}:{SHELL_AND_TOOLS}", bin.display()).into();
        config.agent_env.user_home = Some(your_home.path().to_path_buf());
    });
    let repo = repo_with_readme("# api\n");
    let arms = Arms::open(takod, &[repo.path()]);
    let arm = arms.start("opencode", &prompt_with(calls));
    let started: ArmStarted = arms.next_of(method::ARM_STARTED, &arm);
    let mut asked = Vec::new();
    loop {
        let next = arms.next_where(|notification| {
            arm_of(notification) == Some(&arm.0)
                && [
                    method::PERMISSION_ASKED,
                    method::ARM_TURN_ENDED,
                    method::ARM_FAILED,
                ]
                .contains(&notification.method.as_str())
        });
        if next.method != method::PERMISSION_ASKED {
            assert_eq!(next.method, method::ARM_TURN_ENDED, "{next:?}");
            break;
        }
        let question: PermissionAsked = params(&next);
        arms.app
            .answer_permission(&question.permission, "once")
            .unwrap();
        asked.push(question);
    }
    Outcome {
        folder: started.folder,
        asked,
        results: model.tool_results(),
        _arms: arms,
    }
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
    assert!(ended.has("note.txt") && ended.has("allowed.txt"));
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
    let kinds: Vec<&Value> = ended
        .asked
        .iter()
        .map(|asked| &asked.tool_call["kind"])
        .collect();
    assert_eq!(kinds, ["edit", "execute"]);
    assert!(ended.has("note.txt") && ended.has("made.txt"));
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
