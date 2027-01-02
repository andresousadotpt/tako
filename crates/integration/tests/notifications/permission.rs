use std::path::Path;
use std::sync::Arc;

use serde_json::json;
use tako_integration::TestTakod;
use tako_integration::arms::{Arms, FakeAgent, write_agents};
use tako_integration::fake_notifier::FakeNotifier;
use tako_integration::git::repo_with_readme;
use tako_integration::{next_notification_named, next_request};
use tako_protocol::notifier::About;
use tako_protocol::types::ClientKind;
use tako_protocol::types::SessionOpenParams;
use tako_protocol::{Outcome, method};
use tako_testkit::TempHome;
use tempfile::TempDir;

use super::FAKE_AGENT;

const ASKS: &str = "steps:\n    - expect: initialize\n    - expect: session/new\n    - expect: session/prompt\n    - ask_permission:\n          tool_call: { toolCallId: run-1, title: npm test, kind: execute }\n          expect: allow_once\n    - end_turn\n";

struct Asking {
    arms: Arms,
    notifier: Arc<FakeNotifier>,
    repo: TempDir,
}

fn with_no_app() -> Asking {
    let home = TempHome::new();
    let agent = FakeAgent {
        name: "fake",
        script: ASKS,
        extra: "",
    };
    write_agents(home.path(), Path::new(FAKE_AGENT), &[agent]);
    let notifier = FakeNotifier::that(&[]);
    let takod = TestTakod::start_in(home, |config| {
        config.shipped_agents = Vec::new();
        notifier.put_in(config);
    });
    let repo = repo_with_readme("# api\n");
    let client = takod.connect_as(ClientKind::Test);
    let params = SessionOpenParams {
        folders: vec![repo.path().to_path_buf()],
        model: None,
        new: false,
    };
    let session = client.open_session_with(&params).unwrap().session;
    Asking {
        arms: Arms {
            takod,
            app: client,
            session,
        },
        notifier,
        repo,
    }
}

#[test]
fn an_agent_that_asks_with_tako_closed_notifies_you_until_you_answer() {
    let Asking {
        arms,
        notifier,
        repo: _repo,
    } = with_no_app();
    arms.start("fake", "Run the tests");
    let posted = notifier.next();
    assert_eq!(
        posted.key.about(),
        Some(About::Session(arms.session.clone()))
    );
    assert!(
        posted.title.ends_with(" asks to run a command"),
        "{posted:?}"
    );
    assert_eq!(posted.text, "npm test");

    let app = arms.takod.connect_as(ClientKind::App);
    let show = next_request(&app);
    app.respond(show.id, Outcome::Success(json!({}))).unwrap();
    let asked = app.list_permissions(None).unwrap().permissions.remove(0);
    app.answer_permission(&asked.permission, "allow-once")
        .unwrap();
    notifier.until_cleared(&posted.key);
}

#[test]
fn an_agent_that_asks_with_tako_open_makes_no_notification() {
    let Asking {
        arms,
        notifier,
        repo: _repo,
    } = with_no_app();
    let app = arms.takod.connect_as(ClientKind::App);
    arms.start("fake", "Run the tests");
    next_notification_named(&app, method::PERMISSION_ASKED);
    notifier.stays_quiet();
}
