mod another_disk;
mod stopped;

use serde_json::Value;
use tako_integration::terminals::TerminalSetup;
use tako_protocol::arm::{ArmUpdate, SavedAsAFolderUpdate};
use tako_protocol::scratch::{CantSaveThereData, ScratchSaveAsParams, WhyNotThere};
use tako_protocol::trust::TrustState;
use tako_protocol::{CallError, Client};

use super::*;

const SERVER: &str = r#"{"mcpServers": {"postgres": {"command": "postgres-mcp"}}}"#;

struct Saving {
    agent: OneAgent,
    arms: Arms,
    scratch: PathBuf,
    code: tempfile::TempDir,
}

impl Saving {
    fn new(turns: &str) -> Saving {
        Saving::with(agent(turns))
    }

    fn with(agent: OneAgent) -> Saving {
        let arms = agent.open_with_config(&[], as_the_app);
        Saving {
            scratch: folder_of(&agent, &arms.session),
            agent,
            arms,
            code: tempfile::tempdir().unwrap(),
        }
    }

    fn to(&self) -> PathBuf {
        self.code.path().join("btree")
    }

    fn save(&self) -> Result<PathBuf, CallError> {
        save(&self.arms.app, &self.arms.session, &self.to())
    }

    fn start_takod_again(self) -> Saving {
        let session = self.arms.session.clone();
        drop(self.arms);
        Saving {
            arms: start_again_as_the_app(&self.agent, &session),
            ..self
        }
    }

    fn is_not_moved(&self) {
        let shown = info(&self.arms);
        assert_eq!(shown.folders, std::slice::from_ref(&self.scratch));
        assert_eq!(shown.scratch.as_ref(), Some(&self.scratch));
        assert!(!self.agent.saved(&self.arms).contains("saving"));
    }

    fn is_in(&self, to: &Path) {
        let shown = info(&self.arms);
        assert_eq!(shown.folders, [to.to_path_buf()]);
        assert_eq!(shown.scratch, None);
        assert_eq!(shown.repos.len(), 1);
        assert_eq!(shown.repos[0].folder, to);
        for arm in &shown.arms {
            assert_eq!(arm.your_folder.as_deref(), Some(to));
        }
    }
}

fn as_the_app(config: &mut takod::Config) {
    config.app_rule = takod::app_check::AppRule::ThisProcess;
}

fn start_again_as_the_app(agent: &OneAgent, session: &SessionId) -> Arms {
    let takod = TestTakod::start_shared(Arc::clone(&agent.home), |config| {
        config.shipped_agents = Vec::new();
        as_the_app(config);
    });
    let app = takod.connect_as(ClientKind::App);
    Arms {
        takod,
        app,
        session: session.clone(),
    }
}

fn save(app: &Client, session: &SessionId, to: &Path) -> Result<PathBuf, CallError> {
    let params = ScratchSaveAsParams {
        session: session.clone(),
        to: to.to_path_buf(),
    };
    app.save_as_a_folder(&params).map(|saved| saved.folder)
}

fn replayed(who: &str, text: &str) -> String {
    format!(
        "              - {{ sessionUpdate: {who}_message_chunk, content: {{ type: text, text: \"{text}\" }} }}\n"
    )
}

fn new_agent_sessions(agent: &OneAgent) -> Vec<Value> {
    let requests = agent.requests().into_iter();
    requests
        .filter(|request| request["method"] == "session/new")
        .collect()
}

fn wait_until(what: &str, is_true: impl Fn() -> bool) {
    let started = Instant::now();
    while !is_true() {
        assert!(started.elapsed() < WAIT, "{what} didn't happen in time");
        thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn the_files_and_the_session_go_to_the_new_folder() {
    let saving = Saving::new(WRITES);
    let arm = start_and_end_the_turn(&saving.arms);
    let copies = saving
        .agent
        .home
        .path()
        .join(format!("sessions/{}/copies", saving.arms.session));
    assert_eq!(fs::read_dir(&copies).unwrap().count(), 1);
    assert_eq!(saving.save().unwrap(), saving.to());
    saving.is_in(&saving.to());
    assert_eq!(info(&saving.arms).mode, PermissionMode::Ask);
    assert_eq!(fs::read(saving.to().join("notes.txt")).unwrap(), b"one");
    assert!(!saving.scratch.exists());
    let said = saving.arms.next_where(|told| {
        let update = told.params.as_ref().map(|params| &params["update"]);
        update.is_some_and(|update| SavedAsAFolderUpdate::of(update).is_some())
    });
    let said: ArmUpdate = serde_json::from_value(said.params.unwrap()).unwrap();
    let line = SavedAsAFolderUpdate::of(&said.update).unwrap();
    assert_eq!((said.arm, line.folder), (arm.clone(), saving.to()));
    let thread = texts(&saving.arms.app.arm_history(&arm).unwrap().updates);
    assert_eq!(thread, ["Plan a trip", "Done", "_tako/saved_as_a_folder"]);
    let saved = saving.agent.saved(&saving.arms);
    assert!(!saved.contains("scratch"), "{saved}");
}

#[test]
fn takod_runs_no_filter_an_arm_set_before_the_save() {
    let saving = Saving::new(&format!("{WRITES}{TURN}"));
    start_and_end_the_turn(&saving.arms);
    let mark = saving.agent.home.path().join("ran");
    let command = format!("touch '{}'; cat", mark.display());
    git(&saving.scratch, &["init", "--quiet"]);
    fs::write(saving.scratch.join(".gitattributes"), "* filter=planted\n").unwrap();
    git(&saving.scratch, &["add", "."]);
    git(&saving.scratch, &["commit", "--quiet", "-m", "First"]);
    for way in ["clean", "smudge"] {
        let name = format!("filter.planted.{way}");
        git(&saving.scratch, &["config", &name, &command]);
    }
    saving.save().unwrap();
    let params = saving.arms.params(None, "fake", "Go on");
    let error = rpc_error(saving.arms.app.start_arm(&params));
    assert!(
        error.message.contains("filter.planted"),
        "{}",
        error.message
    );
    assert!(!mark.exists());
}

#[test]
fn an_arm_goes_on_there_and_knows_its_old_thread() {
    let saving = Saving::new(&format!("{WRITES}{TURN}{TURN}"));
    let arm = start_and_end_the_turn(&saving.arms);
    saving.save().unwrap();
    for prompt in ["Add a test", "Thanks"] {
        saving.arms.app.prompt_arm(&arm, prompt).unwrap();
        turn_ends(&saving.arms, &arm);
    }
    let folders: Vec<PathBuf> = new_agent_sessions(&saving.agent)
        .iter()
        .map(|request| PathBuf::from(request["params"]["cwd"].as_str().unwrap()))
        .collect();
    assert_eq!(folders, [saving.scratch.clone(), saving.to()]);
    let sent = saving.agent.prompts_sent();
    assert!(sent[1].contains("User: Plan a trip\nYou: Done"), "{sent:?}");
    assert!(sent[1].contains(&saving.to().display().to_string()));
    assert!(sent[1].ends_with("\n\nAdd a test"));
    assert_eq!(sent[2], "Thanks");
    let thread = texts(&saving.arms.app.arm_history(&arm).unwrap().updates);
    let shown = [
        "Plan a trip",
        "Done",
        "_tako/saved_as_a_folder",
        "Add a test",
        "_tako/writes_in_your_folder",
        "Done",
        "Thanks",
        "Done",
    ];
    assert_eq!(thread, shown);
    assert!(listed_arm(&saving.arms, &arm).has_agent_session);
}

#[test]
fn an_arm_still_knows_its_old_thread_after_takod_starts_again() {
    let saving = Saving::new(WRITES);
    let arm = start_and_end_the_turn(&saving.arms);
    saving.save().unwrap();
    let saving = saving.start_takod_again();
    saving.is_in(&saving.to());
    saving.agent.write_script(&format!("{LOADS}{NEW}{TURN}"));
    saving.arms.app.prompt_arm(&arm, "Add a test").unwrap();
    turn_ends(&saving.arms, &arm);
    let last = saving.agent.prompts_sent().pop().unwrap();
    assert!(last.contains("User: Plan a trip\nYou: Done"), "{last}");
    let thread = texts(&saving.arms.app.arm_history(&arm).unwrap().updates);
    assert_eq!(
        thread,
        ["Add a test", "_tako/writes_in_your_folder", "Done"]
    );
}

#[test]
fn a_thread_that_no_app_showed_since_the_start_is_loaded_first() {
    let saving = Saving::new(WRITES);
    let arm = start_and_end_the_turn(&saving.arms);
    let saving = saving.start_takod_again();
    saving.agent.write_script(&format!(
        "{LOADS}    - expect:\n          method: session/load\n          updates:\n{}{}",
        replayed("user", "Plan a trip"),
        replayed("agent", "Done")
    ));
    saving.save().unwrap();
    saving.agent.write_script(&format!("{LOADS}{NEW}{TURN}"));
    saving.arms.app.prompt_arm(&arm, "Add a test").unwrap();
    turn_ends(&saving.arms, &arm);
    let last = saving.agent.prompts_sent().pop().unwrap();
    assert!(last.contains("User: Plan a trip\nYou: Done"), "{last}");
}

#[test]
fn tako_asks_again_before_it_trusts_the_config_there() {
    let saving = Saving::new(TURN);
    fs::create_dir(saving.scratch.join(".agents")).unwrap();
    fs::write(saving.scratch.join(".agents/mcp.json"), SERVER).unwrap();
    let app = &saving.arms.app;
    let report = app.get_repo_trust(saving.scratch.as_path()).unwrap();
    app.set_repo_trust(saving.scratch.as_path(), &report.digest)
        .unwrap();
    let state = |folder: &Path| app.get_repo_trust(folder).unwrap().state;
    assert_eq!(state(&saving.scratch), TrustState::Trusted);
    saving.save().unwrap();
    assert_eq!(state(&saving.to()), TrustState::Untrusted);
}

#[test]
fn a_repo_that_an_arm_made_counts_from_then_on() {
    let saving = Saving::new(WRITES);
    start_and_end_the_turn(&saving.arms);
    git(&saving.scratch, &["init", "--quiet"]);
    git(&saving.scratch, &["add", "notes.txt"]);
    git(&saving.scratch, &["commit", "--quiet", "-m", "First"]);
    assert!(info(&saving.arms).repos[0].repo.is_a_folder());
    saving.save().unwrap();
    let repo = info(&saving.arms).repos[0].repo.clone();
    assert!(!repo.is_a_folder(), "{repo}");
}

#[test]
fn a_place_with_files_is_refused_and_nothing_changes() {
    let saving = Saving::new(WRITES);
    let arm = start_and_end_the_turn(&saving.arms);
    fs::create_dir(saving.to()).unwrap();
    fs::write(saving.to().join("notes.txt"), "yours").unwrap();
    let error = rpc_error(saving.save());
    assert_eq!(error.code, code::CANT_SAVE_THERE);
    let data: CantSaveThereData = error.data_as().unwrap();
    assert_eq!((data.to, data.why), (saving.to(), WhyNotThere::NotEmpty));
    assert_eq!(fs::read(saving.to().join("notes.txt")).unwrap(), b"yours");
    assert_eq!(fs::read(saving.scratch.join("notes.txt")).unwrap(), b"one");
    saving.is_not_moved();
    assert!(listed_arm(&saving.arms, &arm).has_agent_session);
}

#[test]
fn an_arm_at_work_is_never_moved() {
    for mode in [PermissionMode::AcceptEdits, PermissionMode::ReadOnly] {
        never_moves_an_arm_at_work_in(mode);
    }
}

fn never_moves_an_arm_at_work_in(mode: PermissionMode) {
    let saving =
        Saving::new("    - expect: session/prompt\n    - text: Reading\n    - wait_for_cancel\n");
    let (app, session) = (&saving.arms.app, &saving.arms.session);
    app.set_session_mode(session, mode).unwrap();
    let arm = saving.arms.start("fake", "Plan a trip");
    let _: ArmStarted = saving.arms.next_of(method::ARM_STARTED, &arm);
    let error = rpc_error(saving.save());
    assert_eq!(error.code, code::ARM_BUSY, "{mode:?}");
    assert!(!saving.to().exists());
    saving.is_not_moved();
}

#[test]
fn a_running_shell_keeps_the_folder_where_it_is() {
    let setup = TerminalSetup::with_shell("exec /bin/cat");
    let app = setup.takod.connect_as(ClientKind::App);
    let opened = app.open_new_session(Vec::new(), None).unwrap();
    let scratch = opened.scratch.unwrap();
    let shell = setup.try_to_open(&opened.session, &scratch).unwrap();
    let to = setup.folder.join("btree");
    let error = rpc_error(save(&app, &opened.session, &to));
    assert_eq!(
        error.message,
        "A shell runs in the scratch folder. End it, then save."
    );
    assert!(scratch.is_dir() && !to.exists());
    app.close_terminal(&shell.terminal).unwrap();
    wait_until("a save", || save(&app, &opened.session, &to).is_ok());
    assert!(to.is_dir() && !scratch.exists());
}

#[test]
fn a_session_in_a_folder_of_yours_has_nothing_to_save() {
    let agent = agent(TURN);
    let arms = agent.open_with_config(&[agent.repo.path()], as_the_app);
    let code = tempfile::tempdir().unwrap();
    let to = code.path().join("btree");
    assert!(save(&arms.app, &arms.session, &to).is_err());
    assert!(!to.exists() && agent.repo.path().join("README.md").exists());
}

#[test]
fn a_second_folder_stays_in_the_session() {
    let saving = Saving::new(WRITES);
    start_and_end_the_turn(&saving.arms);
    let yours = tempfile::tempdir().unwrap();
    let app = &saving.arms.app;
    app.add_folder(&saving.arms.session, yours.path().to_path_buf())
        .unwrap();
    saving.save().unwrap();
    let folders = info(&saving.arms).folders;
    assert_eq!(folders, [saving.to(), yours.path().to_path_buf()]);
}
