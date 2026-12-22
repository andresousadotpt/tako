use std::fmt::Debug;
use std::path::Path;
use std::sync::{Mutex, Once};

use tako_integration::TestTakod;
use tako_integration::arms::{Arms, FakeAgent, write_agents};
use tako_integration::git::repo_with_readme;
use tako_protocol::arm::{ArmFailed, ArmTurnEnded};
use tako_protocol::method;
use tako_redact::REDACTED;
use tako_testkit::{TempHome, sample};
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Metadata, Subscriber};

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");

const SIGNED_OUT: &str = "Claude Code isn't signed in. Sign in with its own CLI.";

static LOGGED: Mutex<String> = Mutex::new(String::new());
static LOG_STARTED: Once = Once::new();

struct Log;

impl Visit for Log {
    fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
        let line = format!("{field}={value:?}\n");
        LOGGED.lock().unwrap().push_str(&line);
    }
}

impl Subscriber for Log {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        metadata.target().starts_with("takod")
    }

    fn new_span(&self, _: &Attributes<'_>) -> Id {
        Id::from_u64(1)
    }

    fn record(&self, _: &Id, _: &Record<'_>) {}

    fn record_follows_from(&self, _: &Id, _: &Id) {}

    fn event(&self, event: &Event<'_>) {
        event.record(&mut Log);
    }

    fn enter(&self, _: &Id) {}

    fn exit(&self, _: &Id) {}
}

fn with_script(script: &str) -> (Arms, tempfile::TempDir) {
    LOG_STARTED.call_once(|| tracing::subscriber::set_global_default(Log).unwrap());
    let home = TempHome::new();
    let agent = FakeAgent {
        name: "claude-code",
        script,
        extra: "shown_name: Claude Code\n",
    };
    write_agents(home.path(), Path::new(FAKE_AGENT), &[agent]);
    let takod = TestTakod::start_in(home, |config| config.shipped_agents = Vec::new());
    let repo = repo_with_readme("# api\n");
    (Arms::open(takod, &[repo.path()]), repo)
}

#[test]
fn an_agent_that_says_it_at_the_start_shows_how_to_sign_in() {
    for refusal in ["Authentication required", "Authentication required: 401"] {
        let (arms, _repo) = with_script(&format!(
            "steps:\n    - expect: initialize\n    - expect:\n          method: session/new\n          error: {{ code: -32000, message: \"{refusal}\" }}\n"
        ));
        let arm = arms.start("claude-code", "Fix the bug");
        let failed: ArmFailed = arms.next_of(method::ARM_FAILED, &arm);
        assert_eq!(failed.code, -32000);
        assert_eq!(failed.message, SIGNED_OUT);
    }
}

#[test]
fn an_agent_that_says_it_at_the_prompt_shows_how_to_sign_in_and_still_runs() {
    let (arms, _repo) = with_script(
        "steps:\n    - expect: initialize\n    - expect: session/new\n    - expect: session/prompt\n    - error: { code: -32000, message: Authentication required }\n    - expect: session/prompt\n    - end_turn\n",
    );
    let arm = arms.start("claude-code", "Fix the bug");
    let failed: ArmFailed = arms.next_of(method::ARM_TURN_FAILED, &arm);
    assert_eq!(failed.message, SIGNED_OUT);
    arms.app.prompt_arm(&arm, "Try again").unwrap();
    let ended: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    assert_eq!(ended.stop_reason, "end_turn");
}

#[test]
fn another_error_with_the_same_code_keeps_its_own_text() {
    let (arms, _repo) = with_script(
        "steps:\n    - expect: initialize\n    - expect: session/new\n    - expect: session/prompt\n    - error: { code: -32000, message: Connection closed }\n",
    );
    let arm = arms.start("claude-code", "Fix the bug");
    let failed: ArmFailed = arms.next_of(method::ARM_TURN_FAILED, &arm);
    assert_eq!(failed.message, "Connection closed");
}

#[test]
fn the_agents_own_text_goes_to_the_log_with_secrets_removed() {
    let token = sample::github_token();
    let (arms, _repo) = with_script(&format!(
        "steps:\n    - expect: initialize\n    - expect:\n          method: session/new\n          error: {{ code: -32000, message: \"Authentication required: wrong account for {token}\" }}\n"
    ));
    let arm = arms.start("claude-code", "Fix the bug");
    let failed: ArmFailed = arms.next_of(method::ARM_FAILED, &arm);
    assert_eq!(failed.message, SIGNED_OUT);
    let logged = LOGGED.lock().unwrap().clone();
    let expected = format!("Authentication required: wrong account for {REDACTED}");
    assert!(logged.contains(&expected), "{logged}");
    assert!(!logged.contains(&token), "{logged}");
}
