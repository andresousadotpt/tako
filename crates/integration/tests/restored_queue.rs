use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::Value;
use tako_integration::TestTakod;
use tako_integration::arms::{Arms, FakeAgent, params, script_path, write_agents};
use tako_integration::git::repo_with_readme;
use tako_protocol::arm::{ArmId, ArmPaused, ArmStarted, ArmTurnEnded, ArmUpdate};
use tako_protocol::method;
use tako_redact::REDACTED;
use tako_testkit::{TempHome, sample};

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");

const LOADS: &str = "steps:\n    - expect:\n          method: initialize\n          reply: { agentCapabilities: { loadSession: true } }\n";

const LIMIT: &str = "    - error:\n          code: -32003\n          message: Rate limit reached\n          data: { resetsAt: \"2999-01-01T00:00:00Z\" }\n";

struct Restart {
    home: Arc<TempHome>,
    repo: tempfile::TempDir,
    arm: ArmId,
    session_file: PathBuf,
    shown_before: Vec<(String, String)>,
}

impl Restart {
    fn after_a_limit(turn: &str, waiting: &[&str]) -> Restart {
        let home = Arc::new(TempHome::new());
        let repo = repo_with_readme("# api\n");
        let script = format!(
            "{LOADS}    - expect: session/new\n    - expect: session/prompt\n{turn}{LIMIT}"
        );
        let agent = FakeAgent {
            name: "fake",
            script: &script,
            extra: "",
        };
        write_agents(home.path(), Path::new(FAKE_AGENT), &[agent]);
        let arms = open(&home, repo.path());
        let arm = arms.start("fake", "Fix the bug");
        let _: ArmPaused = arms.next_of(method::ARM_PAUSED, &arm);
        for prompt in waiting {
            arms.app.prompt_arm(&arm, prompt).unwrap();
        }
        let session_file = home
            .path()
            .join("sessions")
            .join(format!("{}.yaml", arms.session));
        let shown_before = shown(&arms.app.arm_history(&arm).unwrap().updates);
        drop(arms);
        Restart {
            home,
            repo,
            arm,
            session_file,
            shown_before,
        }
    }

    fn shown_after(&self, replay: &[(&str, &str)], answers: &[&str]) -> Vec<(String, String)> {
        let script = format!(
            "log: {}\n{LOADS}    - expect:\n          method: session/load\n          updates:\n{}{}",
            serde_json::to_string(&self.log()).unwrap(),
            replay
                .iter()
                .map(|(who, text)| replayed(who, text))
                .collect::<String>(),
            answers.iter().map(|text| answer(text)).collect::<String>(),
        );
        fs::write(script_path(self.home.path(), "fake"), script).unwrap();
        let arms = open(&self.home, self.repo.path());
        let mut seen = Vec::new();
        let _: ArmStarted = arms.next_of(method::ARM_STARTED, &self.arm);
        for _ in answers {
            seen.extend(arms.until(|notification| notification.method == method::ARM_TURN_ENDED));
        }
        let ended: ArmTurnEnded = params(seen.last().unwrap());
        assert_eq!(ended.stop_reason, "end_turn");
        let sent: Vec<Value> = seen
            .iter()
            .filter(|notification| notification.method == method::ARM_UPDATE)
            .map(|notification| params::<ArmUpdate>(notification).update)
            .collect();
        let history = arms.app.arm_history(&self.arm).unwrap().updates;
        assert_eq!(shown(&sent), shown(&history));
        shown(&history)
    }

    fn log(&self) -> PathBuf {
        self.home.path().join("requests.jsonl")
    }

    fn prompts_sent(&self) -> Vec<String> {
        fs::read_to_string(self.log())
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
            .filter(|request| request["method"] == "session/prompt")
            .map(|request| text_of(&request["params"]["prompt"][0]))
            .collect()
    }
}

fn open(home: &Arc<TempHome>, repo: &Path) -> Arms {
    let takod = TestTakod::start_shared(Arc::clone(home), |config| {
        config.shipped_agents = Vec::new();
    });
    Arms::open(takod, &[repo])
}

fn replayed(who: &str, text: &str) -> String {
    format!(
        "              - {{ sessionUpdate: {who}_message_chunk, content: {{ type: text, text: \"{text}\" }} }}\n"
    )
}

fn answer(text: &str) -> String {
    format!("    - expect: session/prompt\n    - text: {text}\n    - end_turn\n")
}

fn text_of(content: &Value) -> String {
    content["text"].as_str().unwrap().to_string()
}

fn shown(updates: &[Value]) -> Vec<(String, String)> {
    updates
        .iter()
        .map(|update| {
            let kind = update["sessionUpdate"].as_str().unwrap();
            let who = kind.strip_suffix("_message_chunk").unwrap();
            (who.to_string(), text_of(&update["content"]))
        })
        .collect()
}

fn lines(expected: &[(&str, &str)]) -> Vec<(String, String)> {
    expected
        .iter()
        .map(|(who, text)| (who.to_string(), text.to_string()))
        .collect()
}

#[test]
fn waiting_prompts_show_after_the_replay_with_secrets_removed() {
    let token = sample::github_token();
    let restart = Restart::after_a_limit("", &[&format!("Deploy it with {token}")]);
    let shown = restart.shown_after(
        &[("user", "Write the docs"), ("agent", "Docs done.")],
        &["Fixed.", "Deployed."],
    );
    let deploy = format!("Deploy it with {REDACTED}");
    assert_eq!(
        shown,
        lines(&[
            ("user", "Write the docs"),
            ("agent", "Docs done."),
            ("user", "Fix the bug"),
            ("user", &deploy),
            ("agent", "Fixed."),
            ("agent", "Deployed."),
        ])
    );
    assert_eq!(
        restart.prompts_sent(),
        ["Fix the bug".to_string(), format!("Deploy it with {token}")]
    );
}

#[test]
fn a_prompt_in_the_replay_shows_once() {
    let restart = Restart::after_a_limit("", &["Add a test"]);
    let shown = restart.shown_after(&[("user", "Fix the bug")], &["Fixed.", "Added."]);
    assert_eq!(
        shown,
        lines(&[
            ("user", "Fix the bug"),
            ("user", "Add a test"),
            ("agent", "Fixed."),
            ("agent", "Added."),
        ])
    );
    assert_eq!(restart.prompts_sent(), ["Fix the bug", "Add a test"]);
}

#[test]
fn a_new_prompt_with_the_same_words_as_an_old_one_still_shows() {
    let restart = Restart::after_a_limit("    - text: Reading\n", &["Fix the bug"]);
    let shown = restart.shown_after(
        &[("user", "Fix the bug"), ("agent", "Reading")],
        &["Fixed.", "Again."],
    );
    assert_eq!(
        shown,
        lines(&[
            ("user", "Fix the bug"),
            ("agent", "Reading"),
            ("user", "Fix the bug"),
            ("agent", "Fixed."),
            ("agent", "Again."),
        ])
    );
}

#[test]
fn takos_go_on_never_shows_as_yours() {
    let restart = Restart::after_a_limit("    - text: Reading\n", &[]);
    let before = lines(&[("user", "Fix the bug"), ("agent", "Reading")]);
    assert_eq!(restart.shown_before, before);
    let shown = restart.shown_after(
        &[("user", "Fix the bug"), ("agent", "Reading")],
        &["Fixed."],
    );
    assert_eq!(
        shown,
        lines(&[
            ("user", "Fix the bug"),
            ("agent", "Reading"),
            ("agent", "Fixed."),
        ])
    );
    assert_eq!(restart.prompts_sent(), ["Go on"]);
}

#[test]
fn a_session_file_with_no_marks_shows_its_prompts() {
    let restart = Restart::after_a_limit("", &["Add a test"]);
    let saved = fs::read_to_string(&restart.session_file).unwrap();
    let unmarked = saved.replace("- resend: Fix the bug", "- Fix the bug");
    assert!(unmarked.contains("- Fix the bug"), "{saved}");
    fs::write(&restart.session_file, unmarked).unwrap();
    let shown = restart.shown_after(
        &[("user", "Write the docs"), ("agent", "Docs done.")],
        &["Fixed.", "Added."],
    );
    assert_eq!(
        shown,
        lines(&[
            ("user", "Write the docs"),
            ("agent", "Docs done."),
            ("user", "Fix the bug"),
            ("user", "Add a test"),
            ("agent", "Fixed."),
            ("agent", "Added."),
        ])
    );
}
