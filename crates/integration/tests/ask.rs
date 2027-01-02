use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;

use serde_json::json;
use tako_integration::arms::{Arms, FakeAgent, rpc_error, write_agents};
use tako_integration::git::repo_with_readme;
use tako_integration::{TestTakod, next_request};
use tako_platform::secrets::SecretStore;
use tako_protocol::arm::{ArmFailed, ArmId, ArmTurnEnded};
use tako_protocol::ask::{ErrorAskParams, ErrorAskResult, ErrorSource, FirstMessage, ShownError};
use tako_protocol::notifier::{About, AppShowParams};
use tako_protocol::task::{LoopLevel, LoopSource};
use tako_protocol::types::{BadFolderData, ClientKind, NotFoundData, SessionId};
use tako_protocol::{CallError, Outcome, code, method};
use tako_redact::REDACTED;
use tako_testkit::{MemorySecretStore, TempHome, sample};

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");

const CRASHES: &str = "steps:\n    - expect: initialize\n    - expect: session/new\n    - expect: session/prompt\n    - send: { sessionUpdate: tool_call, toolCallId: read-1, title: \"Read README.md\", kind: read }\n    - end_turn\n    - expect: session/prompt\n    - crash\n";

struct Asking {
    home: Arc<TempHome>,
    store: Arc<MemorySecretStore>,
    arms: Arms,
    repo: tempfile::TempDir,
}

fn agent_that_prints(home: &Path, stderr: &str) -> PathBuf {
    let program = home.join("leaky-agent");
    fs::write(
        &program,
        format!("#!/bin/sh\necho '{stderr}' >&2\nexec '{FAKE_AGENT}' \"$@\"\n"),
    )
    .unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    program
}

fn takod(home: &Arc<TempHome>, store: &Arc<MemorySecretStore>) -> TestTakod {
    TestTakod::start_shared(Arc::clone(home), |config| {
        config.shipped_agents = Vec::new();
        config.secrets = Arc::clone(store) as _;
    })
}

fn open(stderr: &str, value: &str) -> Asking {
    let home = Arc::new(TempHome::new());
    let program = agent_that_prints(home.path(), stderr);
    let agent = FakeAgent {
        name: "fake",
        script: CRASHES,
        extra: "",
    };
    write_agents(home.path(), &program, &[agent]);
    let store = Arc::new(MemorySecretStore::new());
    store.set("deploy-password", value).unwrap();
    let repo = repo_with_readme("# api\n");
    let arms = Arms::open(takod(&home, &store), &[repo.path()]);
    Asking {
        home,
        store,
        arms,
        repo,
    }
}

fn shown(message: &str, output: &str) -> ShownError {
    ShownError {
        message: message.to_string(),
        output: output.to_string(),
        at: "2026-12-21T10:42:00+01:00".to_string(),
    }
}

impl Asking {
    fn crash(&self) -> (ArmId, ArmFailed) {
        let arm = self.arms.start("fake", "Fix the bug");
        let _: ArmTurnEnded = self.arms.next_of(method::ARM_TURN_ENDED, &arm);
        self.arms.app.prompt_arm(&arm, "Go on").unwrap();
        let failed = self.arms.next_of(method::ARM_FAILED, &arm);
        (arm, failed)
    }

    fn refused(&self, params: &ErrorAskParams) -> tako_protocol::RpcError {
        rpc_error(self.arms.app.ask_about_error(params))
    }

    fn ask(&self, params: ErrorAskParams) -> (ErrorAskResult, SessionId) {
        let client = self.arms.takod.connect_as(ClientKind::Test);
        let asking = thread::spawn(move || -> Result<ErrorAskResult, CallError> {
            client.ask_about_error(&params)
        });
        let show = next_request(&self.arms.app);
        assert_eq!(show.method, method::APP_SHOW);
        let shown: AppShowParams = serde_json::from_value(show.params.unwrap()).unwrap();
        self.arms
            .app
            .respond(show.id, Outcome::Success(json!({})))
            .unwrap();
        let About::Session(session) = shown.about else {
            panic!("{shown:?}");
        };
        (asking.join().unwrap().unwrap(), session)
    }

    fn first_message(&self, session: &SessionId) -> Option<FirstMessage> {
        self.arms.app.get_session(session).unwrap().first_message
    }

    fn session_file(&self, session: &SessionId) -> String {
        let path = self.home.path().join(format!("sessions/{session}.yaml"));
        fs::read_to_string(path).unwrap()
    }
}

fn about(arm: &ArmId, failed: &ArmFailed) -> ErrorAskParams {
    ErrorAskParams {
        source: ErrorSource::Arm { arm: arm.clone() },
        shown: shown(&failed.message, &failed.stderr),
        folder: None,
    }
}

#[test]
fn a_failed_arm_opens_a_session_with_the_error_and_no_secret() {
    let token = sample::github_token();
    let value = sample::password();
    let asking = open(&format!("GIT_TOKEN={token}\npassword {value}"), &value);
    let (arm, failed) = asking.crash();
    assert!(failed.stderr.contains("GIT_TOKEN="), "{}", failed.stderr);
    let (asked, shown_in_app) = asking.ask(about(&arm, &failed));
    assert!(asked.shown);
    assert_eq!(asked.removed, 2);
    assert_eq!(asked.session, shown_in_app);
    assert_ne!(asked.session, asking.arms.session);

    let info = asking.arms.app.get_session(&asked.session).unwrap();
    assert_eq!(info.folders, [asking.repo.path()]);
    assert!(info.arms.is_empty());
    let title = info.title.shown();
    assert_eq!(title, Some("Ask an agent: The arm “fake-1” failed"));
    let message = info.first_message.unwrap();
    assert_eq!(message.removed, 2);
    assert_eq!(message.text.matches(REDACTED).count(), 2);
    let text = &message.text;
    for part in [
        "**The arm “fake-1” failed.** Please find the cause and fix it.\n",
        ", on Mon 21 Dec 2026 at 10:42\n",
        "Error: fake stopped.\n",
        "Steps before: Read README.md\n",
        &format!(" · branch tako/{}/fake-1\n", asking.arms.session),
        &format!("GIT_TOKEN={REDACTED}\n"),
        &format!("password {REDACTED}\n"),
    ] {
        assert!(text.contains(part), "no {part:?} in {text}");
    }
    let file = asking.session_file(&asked.session);
    assert!(file.contains("first_message"), "{file}");
    for text in [text, &file] {
        assert!(!text.contains(&token), "the token is in {text}");
        assert!(!text.contains(&value), "the stored value is in {text}");
    }
}

#[test]
fn the_first_arm_clears_the_first_message() {
    let asking = open("exit 9", "unused");
    let (arm, failed) = asking.crash();
    let (asked, _) = asking.ask(about(&arm, &failed));
    let mut refused = asking.arms.params(None, "nobody", "Hi");
    refused.session = asked.session.clone();
    assert_eq!(
        rpc_error(asking.arms.app.start_arm(&refused)).code,
        code::AGENT_NOT_READY
    );
    assert!(asking.first_message(&asked.session).is_some());
    let mut params = asking.arms.params(None, "fake", "Fix it");
    params.session = asked.session.clone();
    asking.arms.app.start_arm(&params).unwrap();
    assert_eq!(asking.first_message(&asked.session), None);
    assert!(
        !asking
            .session_file(&asked.session)
            .contains("first_message")
    );
}

#[test]
fn the_message_starts_the_debug_loop() {
    let asking = open("exit 9", "unused");
    let (arm, failed) = asking.crash();
    let (asked, _) = asking.ask(about(&arm, &failed));
    let mut params = asking.arms.params(None, "fake", "Fix it");
    params.session = asked.session.clone();

    asking.arms.app.start_arm(&params).unwrap();

    let got = asking.arms.app.get_session(&asked.session).unwrap();
    let task = got.task.expect("no loop started");
    let picked = task.plan.unwrap().loop_choice;
    assert_eq!(task.prompt, "Fix it");
    assert_eq!(picked.runs, "debug");
    let from = |level: &&LoopLevel| level.name.is_some();
    assert_eq!(
        picked.levels.iter().find(from).map(|level| level.from),
        Some(LoopSource::Session)
    );
}

#[test]
fn a_restart_keeps_the_first_message() {
    let asking = open("exit 9", "unused");
    let (arm, failed) = asking.crash();
    let (asked, _) = asking.ask(about(&arm, &failed));
    let before = asking.first_message(&asked.session).unwrap();
    let Asking {
        home,
        store,
        arms,
        repo: _repo,
    } = asking;
    drop(arms);
    let takod = takod(&home, &store);
    let app = takod.connect_as(ClientKind::App);
    let info = app.get_session(&asked.session).unwrap();
    assert_eq!(info.first_message, Some(before));
}

#[test]
fn an_arm_nobody_knows_is_not_found() {
    let asking = open("exit 9", "unused");
    let error = asking.refused(&ErrorAskParams {
        source: ErrorSource::Arm {
            arm: ArmId("fake-9".to_string()),
        },
        shown: shown("fake stopped.", ""),
        folder: None,
    });
    assert_eq!(error.code, code::NOT_FOUND);
    let data: NotFoundData = error.data_as().unwrap();
    assert_eq!((data.kind.as_str(), data.id.as_str()), ("arm", "fake-9"));
}

#[test]
fn a_file_in_the_tako_home_opens_a_session_with_no_folder() {
    let asking = open("exit 9", "unused");
    let settings = asking.home.path().join("settings.yaml");
    fs::write(&settings, "notify: [\n").unwrap();
    let mut params = ErrorAskParams {
        source: ErrorSource::File { path: settings },
        shown: shown("did not find expected ']'", ""),
        folder: None,
    };
    let (asked, _) = asking.ask(params.clone());
    let info = asking.arms.app.get_session(&asked.session).unwrap();
    let scratch = asking.home.path().join("scratch").join(&asked.session.0);
    assert_eq!(info.scratch, Some(scratch.clone()));
    assert_eq!(info.folders, [scratch]);
    let text = info.first_message.unwrap().text;
    assert!(text.contains("settings.yaml” has an error."), "{text}");

    let missing = asking.repo.path().join("gone");
    params.folder = Some(missing.clone());
    let error = asking.refused(&params);
    assert_eq!(error.code, code::BAD_FOLDER);
    assert_eq!(error.data_as::<BadFolderData>().unwrap().path, missing);

    let yours = repo_with_readme("# web\n");
    params.folder = Some(yours.path().to_path_buf());
    let (asked, _) = asking.ask(params);
    let info = asking.arms.app.get_session(&asked.session).unwrap();
    assert_eq!(info.folders, [yours.path()]);
    assert_eq!(info.scratch, None);
}

#[test]
fn a_failed_arm_in_a_scratch_folder_opens_a_scratch_folder_of_its_own() {
    let mut asking = open("exit 9", "unused");
    let failed_in = asking.arms.app.open_new_session(Vec::new(), None).unwrap();
    asking.arms.session = failed_in.session.clone();
    let (arm, failed) = asking.crash();
    let (asked, _) = asking.ask(about(&arm, &failed));
    let info = asking.arms.app.get_session(&asked.session).unwrap();
    assert_ne!(asked.session, failed_in.session);
    assert_ne!(info.scratch, failed_in.scratch);
    assert_eq!(info.folders, [info.scratch.unwrap()]);
    assert_eq!(info.only_reads, None);
}

#[test]
fn a_diff_that_failed_opens_a_session_with_no_secret() {
    let token = sample::github_token();
    let asking = open("exit 9", "unused");
    asking.crash();
    let session = &asking.arms.session;
    let watched = asking.arms.app.watch_worktrees(Some(session)).unwrap();
    let worktree = watched.worktrees[0].worktree.clone();
    let mut params = ErrorAskParams {
        source: ErrorSource::Worktree {
            session: session.clone(),
            worktree: worktree.clone(),
            path: Some("src/deleted.ts".to_string()),
        },
        shown: shown(
            "tako couldn't load this diff",
            &format!("fatal: can't read {token}"),
        ),
        folder: None,
    };
    let (asked, _) = asking.ask(params.clone());
    assert_eq!(asked.removed, 1);
    let info = asking.arms.app.get_session(&asked.session).unwrap();
    assert_eq!(info.folders, [asking.repo.path()]);
    let text = info.first_message.unwrap().text;
    for part in [
        "**The diff of “src/deleted.ts” didn't load.** Please find the cause and fix it.\n",
        "Error: tako couldn't load this diff\n",
        "Files: src/deleted.ts\n",
        &format!("fatal: can't read {REDACTED}\n"),
    ] {
        assert!(text.contains(part), "no {part:?} in {text}");
    }

    params.source = ErrorSource::Worktree {
        session: session.clone(),
        worktree,
        path: Some("../deleted.ts".to_string()),
    };
    assert_eq!(asking.refused(&params).code, code::INVALID_PARAMS);
    params.source = ErrorSource::Worktree {
        session: session.clone(),
        worktree: asking.repo.path().to_path_buf(),
        path: None,
    };
    assert_eq!(asking.refused(&params).code, code::NOT_FOUND);
}

#[test]
fn changes_that_didnt_load_open_a_session_with_no_secret() {
    let token = sample::github_token();
    let asking = open("exit 9", "unused");
    let session = asking.arms.session.clone();
    let mut params = ErrorAskParams {
        source: ErrorSource::Changes {
            session: session.clone(),
            repo: None,
        },
        shown: shown("git failed in api.", &format!("fatal: can't read {token}")),
        folder: None,
    };
    let (asked, _) = asking.ask(params.clone());
    assert_eq!(asked.removed, 1);
    let info = asking.arms.app.get_session(&asked.session).unwrap();
    assert_eq!(info.folders, [asking.repo.path()]);
    let text = info.first_message.unwrap().text;
    let headline = format!("tako couldn't load the changes in the session “{session}”.");
    let log = format!("Log (last 1 line):\n```text\nfatal: can't read {REDACTED}\n```");
    for part in [
        headline.as_str(),
        "Error: git failed in api.\n",
        log.as_str(),
    ] {
        assert!(text.contains(part), "no {part:?} in {text}");
    }

    params.source = ErrorSource::Changes {
        session: SessionId("nope".to_string()),
        repo: None,
    };
    assert_eq!(asking.refused(&params).code, code::NOT_FOUND);
}

#[test]
fn a_delete_that_failed_opens_a_session_with_no_secret() {
    let token = sample::github_token();
    let asking = open("exit 9", "unused");
    let session = asking.arms.session.clone();
    let mut params = ErrorAskParams {
        source: ErrorSource::Delete {
            session: session.clone(),
            repo: None,
        },
        shown: shown(
            "git couldn't remove api's worktree, so the session stays.",
            &format!("error: failed to delete {token}"),
        ),
        folder: None,
    };
    let (asked, _) = asking.ask(params.clone());
    assert_eq!(asked.removed, 1);
    let info = asking.arms.app.get_session(&asked.session).unwrap();
    assert_eq!(info.folders, [asking.repo.path()]);
    let text = info.first_message.unwrap().text;
    let headline = format!("tako couldn't delete the session “{session}”.");
    for part in [
        headline.as_str(),
        "Error: git couldn't remove api's worktree, so the session stays.\n",
        &format!("error: failed to delete {REDACTED}\n"),
    ] {
        assert!(text.contains(part), "no {part:?} in {text}");
    }

    params.source = ErrorSource::Delete {
        session: SessionId("nope".to_string()),
        repo: None,
    };
    assert_eq!(asking.refused(&params).code, code::NOT_FOUND);
}

#[test]
fn a_shell_that_cant_start_opens_a_session_in_its_folder() {
    let asking = open("exit 9", "unused");
    let mut params = ErrorAskParams {
        source: ErrorSource::Terminal {
            session: asking.arms.session.clone(),
            folder: asking.repo.path().to_path_buf(),
        },
        shown: shown("Can't start /bin/gone: no such file", ""),
        folder: None,
    };
    let (asked, _) = asking.ask(params.clone());
    let info = asking.arms.app.get_session(&asked.session).unwrap();
    assert_eq!(info.folders, [asking.repo.path()]);
    let text = info.first_message.unwrap().text;
    assert!(
        text.contains("Error: Can't start /bin/gone: no such file\n"),
        "{text}"
    );

    params.source = ErrorSource::Terminal {
        session: asking.arms.session.clone(),
        folder: asking.home.path().to_path_buf(),
    };
    assert_eq!(asking.refused(&params).code, code::NOT_FOUND);
}
