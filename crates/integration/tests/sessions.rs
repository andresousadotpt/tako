use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use tako_integration::TestTakod;
use tako_integration::arms::{
    Arms, FakeAgent, arm_of, params, rpc_error, script_path, write_agents,
};
use tako_integration::git::{git, repo_with_readme};
use tako_protocol::agent::PermissionMode;
use tako_protocol::arm::{ArmFailed, ArmId, ArmPaused, ArmStartParams, ArmStarted, ArmTurnEnded};
use tako_protocol::mode::ArmMode;
use tako_protocol::session::{ArmState, SessionInfo};
use tako_protocol::storage::RepoId;
use tako_protocol::types::{
    ClientKind, GivenTitle, SessionId, SessionSummary, SessionTitle, TitleFrom,
};
use tako_protocol::{code, method};
use tako_testkit::{TempHome, sample};
use takod::Config;

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");

const HANDSHAKE: &str = "steps:\n    - expect: initialize\n    - expect: session/new\n";

fn one_turn() -> String {
    format!("{HANDSHAKE}    - expect: session/prompt\n    - end_turn\n")
}

fn writes_notes(text: &str, other_folder: &Path) -> String {
    format!(
        "steps:\n    - expect:\n          method: initialize\n          reply: {{ agentCapabilities: {{ sessionCapabilities: {{ additionalDirectories: {{}} }} }} }}\n    - expect:\n          method: session/new\n          params: {{ additionalDirectories: [\"{}\"] }}\n    - expect: session/prompt\n    - write: {{ path: notes.txt, text: \"{text}\" }}\n    - end_turn\n    - expect: session/prompt\n    - end_turn\n",
        other_folder.display()
    )
}

fn start(
    home: Arc<TempHome>,
    agents: &[FakeAgent],
    folders: &[&Path],
    change: impl FnOnce(&mut Config),
) -> Arms {
    write_agents(home.path(), Path::new(FAKE_AGENT), agents);
    let takod = TestTakod::start_shared(home, |config| {
        config.shipped_agents = Vec::new();
        change(config);
    });
    Arms::open(takod, folders)
}

fn fake(script: &str) -> FakeAgent<'_> {
    FakeAgent {
        name: "fake",
        script,
        extra: "",
    }
}

fn repos_of(arms: &Arms, folders: &[&Path]) -> Vec<RepoId> {
    let has_every_folder = |session: &SessionInfo| {
        folders
            .iter()
            .all(|folder| session.repos.iter().any(|repo| repo.folder == *folder))
    };
    let changed = arms.next_where(|notification| {
        notification.method == method::SESSION_CHANGED && has_every_folder(&params(notification))
    });
    let session: SessionInfo = params(&changed);
    folders
        .iter()
        .filter_map(|folder| session.repos.iter().find(|repo| repo.folder == *folder))
        .map(|repo| repo.repo.clone())
        .collect()
}

fn started(arms: &Arms, arm: &ArmId) -> PathBuf {
    let started: ArmStarted = arms.next_of(method::ARM_STARTED, arm);
    started.worktree
}

fn session_file(arms: &Arms) -> String {
    let path = arms
        .takod
        .home()
        .join("sessions")
        .join(format!("{}.yaml", arms.session));
    fs::read_to_string(path).unwrap()
}

#[test]
fn two_agents_in_two_repos_each_edit_only_their_own_worktree() {
    let api = repo_with_readme("# api\n");
    let web = repo_with_readme("# web\n");
    let api_script = writes_notes("from api", web.path());
    let web_script = writes_notes("from web", api.path());
    let agents = [
        fake(&api_script),
        FakeAgent {
            name: "other",
            script: &web_script,
            extra: "",
        },
    ];
    let arms = start(
        Arc::new(TempHome::new()),
        &agents,
        &[api.path(), web.path()],
        |_| {},
    );
    let [api_repo, web_repo] = repos_of(&arms, &[api.path(), web.path()])
        .try_into()
        .unwrap();
    let writer = arms.start_in(Some(api_repo.clone()), "fake", "Write notes");
    let reader = arms.start_in(Some(web_repo.clone()), "other", "Write notes");
    let _: Vec<ArmTurnEnded> = arms.each_of(method::ARM_TURN_ENDED, &[&writer, &reader]);
    let session = arms.app.get_session(&arms.session).unwrap();
    let writer_worktree = session.arms[0].worktree.clone().unwrap();
    let reader_worktree = session.arms[1].worktree.clone().unwrap();
    let expected = arms
        .takod
        .home()
        .join("worktrees")
        .join(&api_repo.0)
        .join(&arms.session.0)
        .join(&writer.0);
    assert_eq!(writer_worktree, expected);
    assert_eq!(
        fs::read_to_string(writer_worktree.join("notes.txt")).unwrap(),
        "from api"
    );
    assert_eq!(
        fs::read_to_string(reader_worktree.join("notes.txt")).unwrap(),
        "from web"
    );
    assert!(!api.path().join("notes.txt").exists());
    assert!(!web.path().join("notes.txt").exists());
    assert_eq!(
        git(&writer_worktree, &["branch", "--show-current"]),
        format!("tako/{}/{writer}", arms.session)
    );
    arms.app.stop_arm(&writer).unwrap();
    arms.app.prompt_arm(&reader, "Again").unwrap();
    let ended: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &reader);
    assert_eq!(ended.stop_reason, "end_turn");
    let session = arms.app.get_session(&arms.session).unwrap();
    let states: Vec<(ArmId, ArmState)> = session
        .arms
        .into_iter()
        .map(|arm| (arm.arm, arm.state))
        .collect();
    assert_eq!(
        states,
        [(writer, ArmState::Stopped), (reader, ArmState::Running)]
    );
}

#[test]
fn a_tester_joins_a_writers_worktree() {
    let api = repo_with_readme("# api\n");
    let script = format!(
        "{HANDSHAKE}    - expect: session/prompt\n    - end_turn\n    - expect: initialize\n    - expect: session/new\n    - expect: session/prompt\n    - end_turn\n"
    );
    let tester_script = one_turn();
    let agents = [
        fake(&script),
        FakeAgent {
            name: "tester",
            script: &tester_script,
            extra: "",
        },
    ];
    let arms = start(Arc::new(TempHome::new()), &agents, &[api.path()], |_| {});
    let writer = arms.start("fake", "Write it");
    let writer_worktree = started(&arms, &writer);
    let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &writer);
    let params = ArmStartParams {
        worktree_of: Some(writer.clone()),
        ..arms.params(None, "tester", "Test it")
    };
    let tester = arms.app.start_arm(&params).unwrap().arm;
    assert_eq!(started(&arms, &tester), writer_worktree);
    let ended: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &tester);
    assert_eq!(ended.stop_reason, "end_turn");
}

#[test]
fn a_shared_worktree_runs_one_turn_at_a_time() {
    let api = repo_with_readme("# api\n");
    let writer_script = format!("{HANDSHAKE}    - expect: session/prompt\n    - wait_for_cancel\n");
    let tester_script = one_turn();
    let agents = [
        fake(&writer_script),
        FakeAgent {
            name: "tester",
            script: &tester_script,
            extra: "",
        },
    ];
    let arms = start(Arc::new(TempHome::new()), &agents, &[api.path()], |_| {});
    let writer = arms.start("fake", "Write it");
    started(&arms, &writer);
    let params = ArmStartParams {
        worktree_of: Some(writer.clone()),
        ..arms.params(None, "tester", "Test it")
    };
    let tester = arms.app.start_arm(&params).unwrap().arm;
    started(&arms, &tester);
    std::thread::sleep(std::time::Duration::from_millis(300));
    arms.app.cancel_arm(&writer).unwrap();
    let seen = arms.until(|notification| {
        notification.method == method::ARM_TURN_ENDED && arm_of(notification) == Some(&tester.0)
    });
    let writer_ended = seen.iter().any(|notification| {
        notification.method == method::ARM_TURN_ENDED && arm_of(notification) == Some(&writer.0)
    });
    assert!(writer_ended, "the tester's turn ended before the writer's");
}

#[test]
fn an_unknown_repo_is_refused() {
    let api = repo_with_readme("# api\n");
    let script = one_turn();
    let arms = start(
        Arc::new(TempHome::new()),
        &[fake(&script)],
        &[api.path()],
        |_| {},
    );
    let unknown = Some(RepoId("github.com/acme/nothing".to_string()));
    let error = rpc_error(arms.app.start_arm(&arms.params(unknown, "fake", "Hi")));
    assert_eq!(error.code, code::INVALID_PARAMS);
}

#[test]
fn a_folder_with_no_commit_fails_the_arm_with_gits_message() {
    let empty = tempfile::tempdir().unwrap();
    git(empty.path(), &["init", "--quiet"]);
    git(
        empty.path(),
        &["remote", "add", "origin", "git@github.com:acme/empty.git"],
    );
    let script = one_turn();
    let arms = start(
        Arc::new(TempHome::new()),
        &[fake(&script)],
        &[empty.path()],
        |_| {},
    );
    let arm = arms.start("fake", "Hi");
    let failed: ArmFailed = arms.next_of(method::ARM_FAILED, &arm);
    assert!(
        failed.message.starts_with("Can't create the worktree:"),
        "{}",
        failed.message
    );
}

#[test]
fn adding_a_folder_keeps_the_session_name_and_finds_its_repo() {
    let api = repo_with_readme("# api\n");
    let web = repo_with_readme("# web\n");
    let script = one_turn();
    let arms = start(
        Arc::new(TempHome::new()),
        &[fake(&script)],
        &[api.path()],
        |_| {},
    );
    let added = arms
        .app
        .add_folder(&arms.session, web.path().to_path_buf())
        .unwrap();
    let session = arms.app.get_session(&arms.session).unwrap();
    assert_eq!(session.session, arms.session);
    assert_eq!(session.folders, [api.path(), web.path()]);
    assert!(added.repo.is_some());
    assert!(
        session
            .repos
            .iter()
            .any(|repo| Some(&repo.repo) == added.repo.as_ref())
    );
    assert!(session_file(&arms).contains(&web.path().display().to_string()));
}

#[test]
fn an_arm_has_a_private_temp_folder_until_it_stops() {
    let api = repo_with_readme("# api\n");
    let temp = tempfile::tempdir().unwrap();
    let arm_temp = temp.path().join("arms");
    let script = one_turn();
    let chosen = arm_temp.clone();
    let arms = start(
        Arc::new(TempHome::new()),
        &[fake(&script)],
        &[api.path()],
        |config| {
            config.arm_temp = chosen;
        },
    );
    let arm = arms.start("fake", "Hi");
    started(&arms, &arm);
    let folder = arm_temp.join(&arm.0);
    assert_eq!(fs::metadata(&folder).unwrap().mode() & 0o777, 0o700);
    arms.app.stop_arm(&arm).unwrap();
    assert!(!folder.exists());
}

#[test]
fn a_restart_restores_the_arm_and_its_pause_queue() {
    let home = Arc::new(TempHome::new());
    let api = repo_with_readme("# api\n");
    let limited = "steps:\n    - expect:\n          method: initialize\n          reply: { agentCapabilities: { loadSession: true } }\n    - expect: session/new\n    - expect: session/prompt\n    - error:\n          code: -32003\n          message: Rate limit reached\n          data: { resetsAt: \"2999-01-01T00:00:00Z\" }\n";
    let arms = start(Arc::clone(&home), &[fake(limited)], &[api.path()], |_| {});
    let arm = arms.start("fake", "Fix the bug");
    let worktree = started(&arms, &arm);
    let _: ArmPaused = arms.next_of(method::ARM_PAUSED, &arm);
    let saved = session_file(&arms);
    assert!(saved.contains("agent_session: fake-session"), "{saved}");
    assert!(saved.contains("- resend: Fix the bug"), "{saved}");
    drop(arms);
    let loads = format!(
        "steps:\n    - expect:\n          method: initialize\n          reply: {{ agentCapabilities: {{ loadSession: true }} }}\n    - expect:\n          method: session/load\n          params: {{ sessionId: fake-session, cwd: \"{}\" }}\n    - expect: session/prompt\n    - end_turn\n",
        worktree.display()
    );
    fs::write(script_path(home.path(), "fake"), loads).unwrap();
    let takod = TestTakod::start_shared(home, |config| config.shipped_agents = Vec::new());
    let arms = Arms::open(takod, &[api.path()]);
    assert_eq!(started(&arms, &arm), worktree);
    let ended: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    assert_eq!(ended.stop_reason, "end_turn");
    assert!(!session_file(&arms).contains("- resend: Fix the bug"));
}

const LOADS_ON_INITIALIZE: &str = "    - expect:\n          method: initialize\n          reply: { agentCapabilities: { loadSession: true } }\n";

const RATE_LIMITED: &str = "    - expect: session/new\n    - expect: session/prompt\n    - error:\n          code: -32003\n          message: Rate limit reached\n          data: { resetsAt: \"2999-01-01T00:00:00Z\" }\n";

fn logged(log: &Path, steps: &str) -> String {
    format!(
        "log: {}\nsteps:\n{LOADS_ON_INITIALIZE}{steps}",
        serde_json::to_string(&log.display().to_string()).unwrap()
    )
}

fn logged_methods(log: &Path) -> Vec<String> {
    fs::read_to_string(log)
        .unwrap_or_default()
        .lines()
        .map(|line| {
            let request: serde_json::Value = serde_json::from_str(line).unwrap();
            request["method"].as_str().unwrap().to_string()
        })
        .collect()
}

fn states(arms: &Arms, wanted: &[&ArmId]) -> Vec<ArmState> {
    let session = arms.app.get_session(&arms.session).unwrap();
    wanted
        .iter()
        .map(|arm| {
            session
                .arms
                .iter()
                .find(|listed| listed.arm == **arm)
                .unwrap()
                .state
        })
        .collect()
}

fn restart(home: Arc<TempHome>, folders: &[&Path]) -> Arms {
    let takod = TestTakod::start_shared(home, |config| config.shipped_agents = Vec::new());
    Arms::open(takod, folders)
}

#[test]
fn opening_a_session_starts_only_the_arms_with_a_queue_until_you_prompt_one() {
    let home = Arc::new(TempHome::new());
    let api = repo_with_readme("# api\n");
    let log = home.path().join("requests.jsonl");
    let finishes = format!(
        "steps:\n{LOADS_ON_INITIALIZE}    - expect: session/new\n    - expect: session/prompt\n    - end_turn\n"
    );
    let limited = format!("steps:\n{LOADS_ON_INITIALIZE}{RATE_LIMITED}");
    let agents = [
        fake(&finishes),
        FakeAgent {
            name: "limited",
            script: &limited,
            extra: "",
        },
    ];
    let arms = start(Arc::clone(&home), &agents, &[api.path()], |_| {});
    let first = arms.start("fake", "Fix the bug");
    let second = arms.start("fake", "Write the docs");
    let _: Vec<ArmTurnEnded> = arms.each_of(method::ARM_TURN_ENDED, &[&first, &second]);
    let paused = arms.start("limited", "Add a test");
    let _: ArmPaused = arms.next_of(method::ARM_PAUSED, &paused);
    drop(arms);
    let loads = logged(
        &log,
        "    - expect:\n          method: session/load\n          params: { sessionId: fake-session }\n    - expect: session/prompt\n    - end_turn\n",
    );
    fs::write(script_path(home.path(), "fake"), loads).unwrap();
    let resumes = format!(
        "steps:\n{LOADS_ON_INITIALIZE}    - expect: session/load\n    - expect: session/prompt\n    - end_turn\n"
    );
    fs::write(script_path(home.path(), "limited"), resumes).unwrap();
    let arms = restart(home, &[api.path()]);
    let resumed: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &paused);
    assert_eq!(resumed.stop_reason, "end_turn");
    assert_eq!(
        states(&arms, &[&first, &second]),
        [ArmState::Stopped, ArmState::Stopped]
    );
    assert!(logged_methods(&log).is_empty());
    arms.app.prompt_arm(&second, "Go on").unwrap();
    let ended: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &second);
    assert_eq!(ended.stop_reason, "end_turn");
    assert_eq!(
        logged_methods(&log),
        ["initialize", "session/load", "session/prompt"]
    );
    assert_eq!(
        states(&arms, &[&first, &second]),
        [ArmState::Stopped, ArmState::Running]
    );
}

#[test]
fn opening_a_stopped_arm_loads_its_agent_session() {
    let home = Arc::new(TempHome::new());
    let api = repo_with_readme("# api\n");
    let log = home.path().join("requests.jsonl");
    let arms = start(
        Arc::clone(&home),
        &[fake(&one_turn())],
        &[api.path()],
        |_| {},
    );
    let arm = arms.start("fake", "Fix the bug");
    let worktree = started(&arms, &arm);
    let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    drop(arms);
    let loads = logged(
        &log,
        &format!(
            "    - expect:\n          method: session/load\n          params: {{ sessionId: fake-session, cwd: \"{}\" }}\n",
            worktree.display()
        ),
    );
    fs::write(script_path(home.path(), "fake"), loads).unwrap();
    let arms = restart(home, &[api.path()]);
    assert_eq!(states(&arms, &[&arm]), [ArmState::Stopped]);
    arms.app.arm_history(&arm).unwrap();
    assert_eq!(started(&arms, &arm), worktree);
    assert_eq!(logged_methods(&log), ["initialize", "session/load"]);
}

const CODEX_MODES: &str = "modes:\n    option: mode\n    ask: { value: read-only }\n    accept_edits: { value: workspace-write }\n";

const MODE_OPTIONS: &str = "configOptions: [{ id: mode, name: Mode, type: select, currentValue: agent, options: [{ value: read-only, name: Read }, { value: workspace-write, name: Write }] }]";

#[test]
fn a_restored_arm_starts_in_the_saved_session_mode() {
    let home = Arc::new(TempHome::new());
    let api = repo_with_readme("# api\n");
    let first = format!(
        "steps:\n    - expect:\n          method: initialize\n          reply: {{ agentCapabilities: {{ loadSession: true }} }}\n    - expect:\n          method: session/new\n          reply: {{ {MODE_OPTIONS} }}\n    - expect:\n          method: session/set_config_option\n          params: {{ value: workspace-write }}\n    - expect: session/prompt\n    - end_turn\n    - expect:\n          method: session/set_config_option\n          params: {{ value: read-only }}\n"
    );
    let agent = FakeAgent {
        name: "fake",
        script: &first,
        extra: CODEX_MODES,
    };
    let arms = start(Arc::clone(&home), &[agent], &[api.path()], |_| {});
    let arm = arms.start("fake", "Fix the bug");
    let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    arms.app
        .set_session_mode(&arms.session, PermissionMode::Ask)
        .unwrap();
    assert!(session_file(&arms).contains("mode: ask"));
    drop(arms);
    let restored = format!(
        "steps:\n    - expect:\n          method: initialize\n          reply: {{ agentCapabilities: {{ loadSession: true }} }}\n    - expect:\n          method: session/load\n          reply: {{ {MODE_OPTIONS} }}\n    - expect:\n          method: session/set_config_option\n          params: {{ value: read-only }}\n"
    );
    fs::write(script_path(home.path(), "fake"), restored).unwrap();
    let arms = restart(home, &[api.path()]);
    arms.app.arm_history(&arm).unwrap();
    let mode: ArmMode = arms.next_of(method::ARM_MODE, &arm);
    assert_eq!(mode.mode, Some(PermissionMode::Ask));
}

fn titles(takod: &TestTakod) -> Vec<(String, SessionTitle)> {
    let sessions = takod.connect_as(ClientKind::Test).list_sessions().unwrap();
    let title_of = |session: SessionSummary| (session.session.0, session.title);
    sessions.sessions.into_iter().map(title_of).collect()
}

fn from_your_prompt(text: &str) -> SessionTitle {
    SessionTitle {
        yours: None,
        given: Some(GivenTitle {
            text: text.to_string(),
            from: TitleFrom::Prompt,
        }),
    }
}

#[test]
fn two_tasks_in_one_folder_have_their_own_titles_after_a_restart() {
    let home = Arc::new(TempHome::new());
    let api = repo_with_readme("# api\n");
    let script = one_turn();
    let arms = start(Arc::clone(&home), &[fake(&script)], &[api.path()], |_| {});
    let first = arms.start("fake", "Add retry to sync client\nIt fails on Wi-Fi.");
    let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &first);
    let folders = vec![api.path().to_path_buf()];
    let second = arms.app.open_new_session(folders, None).unwrap().session;
    assert_ne!(second, arms.session);
    let prompt = ArmStartParams {
        session: second.clone(),
        ..arms.params(None, "fake", "Rename users table")
    };
    let other = arms.app.start_arm(&prompt).unwrap().arm;
    let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &other);
    arms.app.rename_session(&second, "Users table").unwrap();
    let renamed = SessionTitle {
        yours: Some("Users table".to_string()),
        ..from_your_prompt("Rename users table")
    };
    let expected = [
        (second.0.clone(), renamed),
        (
            arms.session.0.clone(),
            from_your_prompt("Add retry to sync client"),
        ),
    ];
    assert_eq!(titles(&arms.takod), expected);
    drop(arms);
    let takod = TestTakod::start_shared(home, |config| config.shipped_agents = Vec::new());
    assert_eq!(titles(&takod), expected);
}

#[test]
fn a_rename_reaches_every_app_and_an_empty_title_brings_your_prompt_back() {
    let api = repo_with_readme("# api\n");
    let script = one_turn();
    let home = Arc::new(TempHome::new());
    let arms = start(home, &[fake(&script)], &[api.path()], |_| {});
    let arm = arms.start("fake", "Add retry");
    let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    let token = sample::github_token();
    arms.app
        .rename_session(&arms.session, &format!("Use {token}"))
        .unwrap();
    let changed = arms.next_where(|notification| {
        notification.method == method::SESSION_CHANGED
            && params::<SessionInfo>(notification).title.yours.is_some()
    });
    let yours = params::<SessionInfo>(&changed).title.yours.unwrap();
    assert!(!yours.contains(&token), "{yours}");
    assert!(!session_file(&arms).contains(&token));
    arms.app.rename_session(&arms.session, "  ").unwrap();
    let session = arms.app.get_session(&arms.session).unwrap();
    assert_eq!(session.title, from_your_prompt("Add retry"));
}

#[test]
fn renaming_a_session_nobody_knows_is_not_found() {
    let api = repo_with_readme("# api\n");
    let script = one_turn();
    let home = Arc::new(TempHome::new());
    let arms = start(home, &[fake(&script)], &[api.path()], |_| {});
    let unknown = SessionId("nope".to_string());
    let error = rpc_error(arms.app.rename_session(&unknown, "Retry"));
    assert_eq!(error.code, code::NOT_FOUND);
}
