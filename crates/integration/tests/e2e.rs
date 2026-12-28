use std::fs;
use std::path::{Path, PathBuf};

use serde_json::json;
use tako_integration::arms::{Arms, FakeAgent, arm_of, params, write_agents};
#[cfg(target_os = "macos")]
use tako_integration::development_build::{APP, DevelopmentBuild};
use tako_integration::git::repo_with_readme;
use tako_integration::program::TakodProgram;
#[cfg(target_os = "macos")]
use tako_integration::signed_apps::{is_admitted, refusal, system_protection_is_on};
use tako_protocol::arm::{ArmId, ArmParams, ArmTurnEnded};
use tako_protocol::method;
use tako_protocol::trust::{RepoTrustNotice, TrustState};
use tako_testkit::TempHome;

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");
#[cfg(target_os = "macos")]
const FAKE_APP: &str = env!("CARGO_BIN_EXE_fake-app");

const SETTINGS: &str =
    "permissions:\n    allow:\n        - run(npm test *)\n    deny:\n        - run(rm *)\n";

const REPO_RULES: &str = "allow:\n    - run(cargo fmt *)\n";

const LOOP: &str =
    "name: checks\nlearning: none\nstages:\n    - stage: write\n      arms: [writer]\n";

const REQUESTS: &str = "requests:\n    command: [/rawInput/command]\n";

fn takod_program() -> PathBuf {
    Path::new(FAKE_AGENT).with_file_name("takod")
}

fn ask(id: &str, command: &str, expect: &str) -> String {
    format!(
        "    - ask_permission:\n          tool_call: {{ toolCallId: {id}, title: Run, kind: execute, rawInput: {{ command: {} }} }}\n          expect: {expect}\n",
        json!(command)
    )
}

fn script() -> String {
    let asks = [
        ask("global-allow", "npm test -- --watch=false", "allow_once"),
        ask("global-deny", "rm -rf build", "reject_once"),
        ask("repo-allow", "cargo fmt --check", "allow_once"),
    ];
    format!(
        "steps:\n    - expect: initialize\n    - expect: session/new\n    - expect: session/prompt\n    - text: Running the checks\n{}    - end_turn\n",
        asks.concat()
    )
}

fn home_with_fake_agent() -> TempHome {
    let home = TempHome::new();
    fs::write(home.path().join("settings.yaml"), SETTINGS).unwrap();
    fs::create_dir_all(home.path().join("loops")).unwrap();
    fs::write(home.path().join("loops/checks.yaml"), LOOP).unwrap();
    let script = script();
    let agent = FakeAgent {
        name: "fake",
        script: &script,
        extra: REQUESTS,
    };
    write_agents(home.path(), Path::new(FAKE_AGENT), &[agent]);
    home
}

fn repo_with_rules() -> tempfile::TempDir {
    let repo = repo_with_readme("# api\n");
    fs::create_dir_all(repo.path().join(".tako")).unwrap();
    fs::write(repo.path().join(".tako/permissions.yaml"), REPO_RULES).unwrap();
    repo
}

fn next_trust_state(arms: &Arms<TakodProgram>, folder: &Path) -> TrustState {
    let notification = arms.next_where(|notification| {
        notification.method == method::REPO_TRUST_CHANGED
            && params::<RepoTrustNotice>(notification).folder == folder
    });
    params::<RepoTrustNotice>(&notification).state
}

fn trust(arms: &Arms<TakodProgram>, folder: &Path) {
    next_trust_state(arms, folder);
    let report = arms.app.get_repo_trust(folder).unwrap();
    arms.app.set_repo_trust(folder, &report.digest).unwrap();
    assert_eq!(next_trust_state(arms, folder), TrustState::Trusted);
}

fn run_turn(arms: &Arms<TakodProgram>, arm: &ArmId) -> Vec<String> {
    let seen = arms.until(|notification| {
        [
            method::ARM_TURN_ENDED,
            method::ARM_TURN_FAILED,
            method::ARM_FAILED,
        ]
        .contains(&notification.method.as_str())
            && arm_of(notification) == Some(arm.0.as_str())
    });
    let last = seen.last().unwrap();
    assert_eq!(last.method, method::ARM_TURN_ENDED, "{last:?}");
    assert_eq!(params::<ArmTurnEnded>(last).stop_reason, "end_turn");
    seen.iter()
        .map(|notification| notification.method.clone())
        .collect()
}

#[test]
#[ignore = "needs the takod program: run `make test-e2e`"]
fn a_whole_session_runs_through_the_takod_program() {
    let repo = repo_with_rules();
    let takod = TakodProgram::start(&takod_program(), home_with_fake_agent());
    let arms = Arms::open(takod, &[repo.path()]);
    trust(&arms, repo.path());

    let arm = arms.start("fake", "/checks Run the checks");
    let seen = run_turn(&arms, &arm);
    assert!(
        !seen.iter().any(|name| name == method::PERMISSION_ASKED),
        "{seen:?}"
    );

    arms.app.stop_arm(&arm).unwrap();
    let stopped: ArmParams = arms.next_of(method::ARM_STOPPED, &arm);
    assert_eq!(stopped.arm, arm);
    assert!(
        arms.app
            .stop_session(&arms.session)
            .unwrap()
            .arms
            .is_empty()
    );

    arms.app.stop_all().unwrap();
    assert!(arms.takod.wait_for_exit().success());
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "needs the takod program: run `make test-e2e`"]
fn a_copied_takod_gives_terminals_only_to_the_copied_app() {
    let home = TempHome::new();
    let socket = home.socket_path();
    let build = DevelopmentBuild::with_app(home.path(), FAKE_APP);
    build.add("takod", &takod_program());
    let copy = build.copy(&["takod", APP]);
    let _takod = TakodProgram::start(&copy.join("takod"), home);
    assert_eq!(
        is_admitted(&copy.join(APP), &socket),
        system_protection_is_on()
    );
    let in_the_build_folder = build.add(APP, &copy.join(APP));
    assert!(!is_admitted(&in_the_build_folder, &socket));
    assert!(refusal(&in_the_build_folder, &socket).contains("make run-app"));
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "needs the takod program: run `make test-e2e`"]
fn a_takod_in_a_build_folder_gives_no_terminals() {
    let home = TempHome::new();
    let socket = home.socket_path();
    let build = DevelopmentBuild::with_app(home.path(), FAKE_APP);
    let signed_app = build.copy_app();
    let app = build.add(APP, &signed_app);
    let _takod = TakodProgram::start(&build.add("takod", &takod_program()), home);
    for app in [app, signed_app] {
        assert!(!is_admitted(&app, &socket));
        assert!(refusal(&app, &socket).contains("make run-takod"));
    }
}
