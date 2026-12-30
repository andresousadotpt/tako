use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use tako_integration::arms::{Arms, params, rpc_error};
use tako_integration::git::repo_with_readme;
use tako_integration::one_agent::{LOADS, NEW, OneAgent, TURN, listed_arm};
use tako_protocol::arm::{ArmFailed, ArmId, ArmStarted, ArmTurnEnded};
use tako_protocol::session::{ArmState, SessionDeleteParams};
use tako_protocol::trust::{
    ArmConfig, ChangeKind, LineChange, RepoTrustFileParams, RepoTrustNotice, TrustChangedData,
    TrustPlace, TrustState,
};
use tako_protocol::{code, method};
use tempfile::TempDir;

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");
const AGENT: &str = "fake";
const HOOK: &str = ".claude/hooks/format.sh";
const FORMAT: &str = "#!/bin/sh\nnpm run format\n";
const FORMAT_SRC: &str = "#!/bin/sh\nnpm run format -- src\n";
const SKIPS: &str = "shown_name: Fake Agent\nuntrusted:\n    meta:\n        fake.trustWorkspace: false\nrepo_config: [.claude/hooks]\n";
const CANT_SKIP: &str = "shown_name: Fake Agent\nrepo_config: [.claude/hooks]\n";
const SKIPS_PER_FOLDER: &str = "shown_name: Fake Agent\nuntrusted:\n    meta:\n        fake.folders:\n            \"{folder}\": untrusted\nrepo_config: [.claude/hooks]\n";
const WRITE_LOOP: &str =
    "name: write\nstages:\n    - stage: write\n      per: repo\n      arms: [writer]\n";
const LOAD: &str = "    - expect: session/load\n";

struct Session {
    agent: OneAgent,
    arms: Arms,
}

fn commit(repo: &Path, path: &str, text: &str) {
    write(repo, path, text);
    tako_integration::git::git(repo, &["add", "."]);
    tako_integration::git::git(repo, &["commit", "--quiet", "-m", "Add config"]);
}

fn write(folder: &Path, path: &str, text: &str) {
    let path = folder.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn link(target: &Path, link: &Path) {
    let _ = fs::remove_file(link);
    fs::create_dir_all(link.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(target, link).unwrap();
}

fn off() -> Value {
    json!({ "fake": { "trustWorkspace": false } })
}

fn spellings(folders: &[&Path]) -> BTreeSet<String> {
    folders
        .iter()
        .flat_map(|folder| [folder.to_path_buf(), folder.canonicalize().unwrap()])
        .map(|folder| folder.display().to_string())
        .collect()
}

fn with_another_repo(profile: &str) -> (Session, TempDir) {
    let script = format!("{LOADS}{NEW}{TURN}");
    let agent = OneAgent::with_profile(Path::new(FAKE_AGENT), &script, profile);
    commit(agent.repo.path(), HOOK, FORMAT);
    let web = repo_with_readme("# web\n");
    commit(web.path(), HOOK, FORMAT);
    let arms = agent.open_with(&[web.path()]);
    let session = Session { agent, arms };
    session.trust_repo();
    (session, web)
}

impl Session {
    fn not_trusted_yet(profile: &str) -> Session {
        let script = format!("{LOADS}{NEW}{TURN}");
        let agent = OneAgent::with_profile(Path::new(FAKE_AGENT), &script, profile);
        commit(agent.repo.path(), HOOK, FORMAT);
        let arms = agent.open();
        Session { agent, arms }
    }

    fn trusted(profile: &str) -> Session {
        let session = Session::not_trusted_yet(profile);
        session.trust_repo();
        session
    }

    fn folder(&self) -> &Path {
        self.agent.repo.path()
    }

    fn trust_repo(&self) {
        self.trust_folder(self.folder());
    }

    fn trust_folder(&self, folder: &Path) {
        let report = self.arms.app.get_repo_trust(folder).unwrap();
        self.arms
            .app
            .set_repo_trust(folder, &report.digest)
            .unwrap();
    }

    fn trust_worktree(&self, arm: &ArmId) {
        let report = self.arms.app.get_repo_trust(arm).unwrap();
        self.arms.app.set_repo_trust(arm, &report.digest).unwrap();
    }

    fn start(&self) -> (ArmId, PathBuf) {
        let repo = self.arms.app.get_repo_trust(self.folder()).unwrap().repo;
        let arm = self.arms.start_in(repo, AGENT, "Fix the bug");
        let started: ArmStarted = self.arms.next_of(method::ARM_STARTED, &arm);
        let _: ArmTurnEnded = self.arms.next_of(method::ARM_TURN_ENDED, &arm);
        (arm, started.folder)
    }

    fn join(&self, other: &ArmId) -> ArmId {
        let mut params = self.arms.params(None, AGENT, "Review it");
        params.worktree_of = Some(other.clone());
        self.arms.app.start_arm(&params).unwrap().arm
    }

    fn asked(&self, arm: &ArmId) -> RepoTrustNotice {
        self.notice(method::REPO_TRUST_ASKED, arm)
    }

    fn notice(&self, method: &str, arm: &ArmId) -> RepoTrustNotice {
        let notification = self.arms.next_where(|notification| {
            notification.method == method
                && params::<RepoTrustNotice>(notification).arm.as_ref() == Some(arm)
        });
        params(&notification)
    }

    fn turn_ended(&self, arm: &ArmId) {
        let _: ArmTurnEnded = self.arms.next_of(method::ARM_TURN_ENDED, arm);
    }

    fn config_of(&self, arm: &ArmId) -> ArmConfig {
        listed_arm(&self.arms, arm).config
    }

    fn last_meta(&self, method: &str) -> Value {
        self.agent
            .requests()
            .iter()
            .rev()
            .find(|request| request["method"] == method)
            .unwrap()["params"]["_meta"]
            .clone()
    }

    fn folders_the_agent_skips(&self, method: &str) -> BTreeSet<String> {
        let meta = self.last_meta(method);
        let folders = meta["fake"]["folders"].as_object();
        folders
            .into_iter()
            .flatten()
            .map(|(folder, _)| folder.clone())
            .collect()
    }

    fn comes_back(self, script: &str) -> Session {
        let Session { agent, arms } = self;
        drop(arms);
        agent.write_script(script);
        Session {
            arms: agent.open(),
            agent,
        }
    }

    fn with_a_changed_worktree(profile: &str) -> (Session, ArmId, ArmId) {
        let session = Session::trusted(profile);
        let (writer, worktree) = session.start();
        assert_eq!(session.last_meta("session/new"), Value::Null);
        write(&worktree, HOOK, FORMAT_SRC);
        let reviewer = session.join(&writer);
        (session, writer, reviewer)
    }
}

#[test]
fn an_arm_starts_with_its_config_off_when_its_worktree_has_another_hook() {
    let (session, _, reviewer) = Session::with_a_changed_worktree(SKIPS);
    let asked = session.asked(&reviewer);
    assert_eq!(asked.state, TrustState::Changed);
    assert_eq!(asked.folder, session.folder());
    session.turn_ended(&reviewer);
    assert_eq!(session.last_meta("session/new"), off());
    assert_eq!(session.config_of(&reviewer), ArmConfig::Off);
}

#[test]
fn the_prompt_shows_what_changed_in_the_worktree() {
    let (session, _, reviewer) = Session::with_a_changed_worktree(SKIPS);
    session.asked(&reviewer);
    let report = session.arms.app.get_repo_trust(&reviewer).unwrap();
    assert_eq!(report.arm, Some(reviewer));
    let change = &report.changes[0];
    assert_eq!(change.kind, ChangeKind::Changed);
    assert_eq!((change.added, change.removed), (1, 1));
    assert_eq!(change.agents, ["Fake Agent"]);
    let shown: Vec<(LineChange, &str)> = change
        .lines
        .iter()
        .map(|line| (line.change, line.text.as_str()))
        .collect();
    assert_eq!(
        shown,
        [
            (LineChange::Same, "#!/bin/sh"),
            (LineChange::Removed, "npm run format"),
            (LineChange::Added, "npm run format -- src"),
        ]
    );
}

#[test]
fn a_link_out_of_the_worktree_asks_when_it_leads_somewhere_else() {
    let shared = tempfile::tempdir().unwrap();
    let shared = shared.path().canonicalize().unwrap();
    let hooks = Path::new(".claude/hooks");
    let agent =
        OneAgent::with_profile(Path::new(FAKE_AGENT), &format!("{LOADS}{NEW}{TURN}"), SKIPS);
    link(&shared.join("first"), &agent.repo.path().join(hooks));
    commit(agent.repo.path(), "NOTES.md", "Hooks are shared.\n");
    let arms = agent.open();
    let session = Session { agent, arms };
    session.trust_repo();

    let (writer, worktree) = session.start();
    assert_eq!(session.config_of(&writer), ArmConfig::On);
    link(&shared.join("second"), &worktree.join(hooks));
    let reviewer = session.join(&writer);
    session.asked(&reviewer);
    let report = session.arms.app.get_repo_trust(&reviewer).unwrap();
    let change = &report.changes[0];
    assert_eq!(
        (change.path.as_path(), change.kind),
        (hooks, ChangeKind::Changed)
    );
    assert_eq!(
        change.lines[0].text,
        shared.join("second").display().to_string()
    );
    assert!(change.warnings[0].starts_with("This link is broken."));
}

#[test]
fn after_trust_the_arm_uses_the_config_once_it_starts_again() {
    let (session, _, reviewer) = Session::with_a_changed_worktree(SKIPS);
    session.asked(&reviewer);
    session.turn_ended(&reviewer);
    session.trust_worktree(&reviewer);
    let changed = session.notice(method::REPO_TRUST_CHANGED, &reviewer);
    assert_eq!(changed.state, TrustState::Trusted);
    assert_eq!(session.config_of(&reviewer), ArmConfig::OnAtNextStart);

    session.agent.write_script(&format!("{LOADS}{LOAD}{TURN}"));
    session.arms.app.start_arm_again(&reviewer).unwrap();
    let _: ArmStarted = session.arms.next_of(method::ARM_STARTED, &reviewer);
    assert_eq!(session.last_meta("session/load"), Value::Null);
    assert_eq!(session.config_of(&reviewer), ArmConfig::On);
    assert_eq!(
        listed_arm(&session.arms, &reviewer).state,
        ArmState::Running
    );
}

#[test]
fn start_again_in_a_turn_goes_on_with_it() {
    let (session, _, reviewer) = Session::with_a_changed_worktree(SKIPS);
    session.asked(&reviewer);
    session.turn_ended(&reviewer);
    session.agent.write_script(&format!(
        "{LOADS}{NEW}    - expect: session/prompt\n    - text: Reading\n    - wait_for_cancel\n"
    ));
    let tester = session.join(&reviewer);
    session.asked(&tester);
    session.arms.next_where(|notification| {
        notification.method == method::ARM_UPDATE
            && notification
                .params
                .as_ref()
                .is_some_and(|params| params["update"]["content"]["text"] == "Reading")
    });
    session.trust_worktree(&tester);
    session.agent.write_script(&format!("{LOADS}{LOAD}{TURN}"));
    session.arms.app.start_arm_again(&tester).unwrap();
    session.turn_ended(&tester);
    session.turn_ended(&tester);
    assert_eq!(session.agent.prompts_sent().last().unwrap(), "Go on");
}

#[test]
fn trust_for_one_arm_counts_for_the_others_in_its_worktree() {
    let (session, _, reviewer) = Session::with_a_changed_worktree(SKIPS);
    session.asked(&reviewer);
    let tester = session.join(&reviewer);
    session.asked(&tester);
    session.trust_worktree(&reviewer);
    let changed = session.notice(method::REPO_TRUST_CHANGED, &tester);
    assert_eq!(changed.state, TrustState::Trusted);
}

#[test]
fn trust_for_a_loops_worktree_in_one_repo_doesnt_count_in_another() {
    let (session, web) = with_another_repo(SKIPS);
    session.trust_folder(web.path());
    write(session.agent.home.path(), "loops/write.yaml", WRITE_LOOP);
    session.arms.start(AGENT, "/write Fix the bug");
    let writers: [ArmStarted; 2] =
        std::array::from_fn(|_| params(&session.arms.next(method::ARM_STARTED)));
    let [one, other] = &writers;
    assert_ne!(one.folder, other.folder);
    assert_eq!(one.folder.file_name(), other.folder.file_name());
    for writer in &writers {
        write(&writer.folder, HOOK, FORMAT_SRC);
    }

    let reviewer = session.join(&one.arm);
    session.asked(&reviewer);
    session.trust_worktree(&reviewer);
    let state = |arm: &ArmId| session.arms.app.get_repo_trust(arm).unwrap().state;
    assert_eq!(state(&one.arm), TrustState::Trusted);
    assert_eq!(state(&other.arm), TrustState::Changed);
}

#[test]
fn trust_for_an_arm_leaves_the_repos_record_as_it_was() {
    let (session, _, reviewer) = Session::with_a_changed_worktree(SKIPS);
    session.asked(&reviewer);
    let before = repo_record(&session);
    session.trust_worktree(&reviewer);
    assert_eq!(repo_record(&session), before);
    write(session.folder(), HOOK, FORMAT_SRC);
    let asked = session.arms.next_where(|notification| {
        notification.method == method::REPO_TRUST_ASKED
            && params::<RepoTrustNotice>(notification).arm.is_none()
    });
    assert_eq!(params::<RepoTrustNotice>(&asked).state, TrustState::Changed);
}

fn repo_record(session: &Session) -> String {
    let mut folder = session.arms.takod.home().join("repos");
    while !folder.join("trust.yaml").is_file() {
        folder = fs::read_dir(&folder)
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
    }
    fs::read_to_string(folder.join("trust.yaml")).unwrap()
}

#[test]
fn an_arm_that_comes_back_after_a_restart_is_checked_too() {
    let session = Session::trusted(SKIPS);
    let (writer, worktree) = session.start();
    write(&worktree, HOOK, FORMAT_SRC);
    let session = session.comes_back(&format!("{LOADS}{LOAD}{TURN}"));
    session.arms.app.prompt_arm(&writer, "Go on").unwrap();
    session.asked(&writer);
    session.turn_ended(&writer);
    assert_eq!(session.last_meta("session/load"), off());
}

#[test]
fn trust_refuses_a_worktree_that_changed_while_you_looked() {
    let (session, writer, reviewer) = Session::with_a_changed_worktree(SKIPS);
    session.asked(&reviewer);
    let report = session.arms.app.get_repo_trust(&reviewer).unwrap();
    let worktree = listed_arm(&session.arms, &writer).worktree.unwrap();
    write(&worktree, HOOK, "#!/bin/sh\nnpm run lint\n");
    let refused = session.arms.app.set_repo_trust(&reviewer, &report.digest);
    let error = rpc_error(refused);
    assert_eq!(error.code, code::TRUST_CHANGED);
    let data = error.data_as::<TrustChangedData>().unwrap();
    assert_eq!(data.arm, Some(reviewer.clone()));
    assert_eq!(session.config_of(&reviewer), ArmConfig::Off);
}

#[test]
fn an_agent_that_cant_skip_the_config_doesnt_start_until_you_trust_the_worktree() {
    let (session, _, reviewer) = Session::with_a_changed_worktree(CANT_SKIP);
    session.asked(&reviewer);
    let failed: ArmFailed = session.arms.next_of(method::ARM_FAILED, &reviewer);
    assert_eq!(failed.code, code::NOT_TRUSTED);
    assert_eq!(
        failed.message,
        format!(
            "{reviewer} can't start. Fake Agent can't skip the config in {reviewer}'s worktree, and it isn't what you trusted."
        )
    );
    assert_eq!(session.config_of(&reviewer), ArmConfig::Off);
    assert_eq!(session.agent.prompts_sent(), ["Fix the bug"]);

    session.trust_worktree(&reviewer);
    assert_eq!(session.config_of(&reviewer), ArmConfig::On);
    session.arms.app.start_arm_again(&reviewer).unwrap();
    session.turn_ended(&reviewer);
    assert_eq!(session.agent.prompts_sent(), ["Fix the bug", "Review it"]);
}

#[test]
fn an_agent_that_cant_skip_the_config_doesnt_start_in_a_repo_you_havent_trusted() {
    let session = Session::not_trusted_yet(CANT_SKIP);
    let arm = session.arms.start(AGENT, "Fix the bug");
    let failed: ArmFailed = session.arms.next_of(method::ARM_FAILED, &arm);
    let name = session.folder().file_name().unwrap().to_string_lossy();
    assert_eq!(failed.code, code::NOT_TRUSTED);
    assert_eq!(
        failed.message,
        format!(
            "{arm} can't start. Fake Agent can't skip the config in {name}, and you haven't trusted it."
        )
    );
    assert!(session.agent.methods().is_empty());

    session.trust_repo();
    session.arms.app.start_arm_again(&arm).unwrap();
    session.turn_ended(&arm);
    assert_eq!(session.agent.prompts_sent(), ["Fix the bug"]);
}

#[test]
fn an_agent_that_cant_skip_config_starts_in_a_repo_that_has_none() {
    let script = format!("{LOADS}{NEW}{TURN}");
    let agent = OneAgent::with_profile(Path::new(FAKE_AGENT), &script, CANT_SKIP);
    let session = Session {
        arms: agent.open(),
        agent,
    };
    session.start();
    assert_eq!(session.agent.prompts_sent(), ["Fix the bug"]);
}

#[test]
fn a_changed_worktree_asks_while_another_repo_isnt_trusted() {
    let (session, web) = with_another_repo(SKIPS_PER_FOLDER);
    let (writer, worktree) = session.start();
    assert_eq!(
        session.folders_the_agent_skips("session/new"),
        spellings(&[web.path()])
    );
    write(&worktree, HOOK, FORMAT_SRC);
    let reviewer = session.join(&writer);
    assert_eq!(session.asked(&reviewer).state, TrustState::Changed);
    session.turn_ended(&reviewer);
    assert_eq!(
        session.folders_the_agent_skips("session/new"),
        spellings(&[web.path(), &worktree])
    );
    assert_eq!(session.config_of(&reviewer), ArmConfig::Off);
}

#[test]
fn an_arm_in_a_repo_you_havent_trusted_skips_its_worktree_and_doesnt_ask_about_it() {
    let session = Session::not_trusted_yet(SKIPS_PER_FOLDER);
    let arm = session.arms.start(AGENT, "Fix the bug");
    let seen = session.arms.until(|notification| {
        notification.method == method::ARM_TURN_ENDED
            && params::<ArmTurnEnded>(notification).arm == arm
    });
    let asked_about_an_arm = seen.iter().any(|notification| {
        notification.method == method::REPO_TRUST_ASKED
            && params::<RepoTrustNotice>(notification).arm.is_some()
    });
    assert!(!asked_about_an_arm);
    let worktree = listed_arm(&session.arms, &arm).worktree.unwrap();
    assert_eq!(
        session.folders_the_agent_skips("session/new"),
        spellings(&[session.folder(), &worktree])
    );
    assert_eq!(session.config_of(&arm), ArmConfig::On);
}

#[test]
fn an_arm_that_started_before_you_trusted_the_repo_is_checked_at_its_next_start() {
    let session = Session::not_trusted_yet(SKIPS_PER_FOLDER);
    let (writer, worktree) = session.start();
    write(&worktree, HOOK, FORMAT_SRC);
    session.trust_repo();
    let session = session.comes_back(&format!("{LOADS}{LOAD}{TURN}"));
    session.arms.app.prompt_arm(&writer, "Go on").unwrap();
    assert_eq!(session.asked(&writer).state, TrustState::Changed);
    session.turn_ended(&writer);
    assert_eq!(
        session.folders_the_agent_skips("session/load"),
        spellings(&[&worktree])
    );
    assert_eq!(session.config_of(&writer), ArmConfig::Off);
}

#[test]
fn an_agent_that_cant_skip_the_config_waits_for_its_worktree_and_every_repo() {
    let (session, web) = with_another_repo(CANT_SKIP);
    session.trust_folder(web.path());
    let (writer, worktree) = session.start();
    write(&worktree, HOOK, FORMAT_SRC);
    write(web.path(), HOOK, FORMAT_SRC);
    session.arms.next_where(|notification| {
        notification.method == method::REPO_TRUST_ASKED
            && params::<RepoTrustNotice>(notification).folder == web.path()
            && params::<RepoTrustNotice>(notification).state == TrustState::Changed
    });
    let reviewer = session.join(&writer);
    session.asked(&reviewer);
    let failed: ArmFailed = session.arms.next_of(method::ARM_FAILED, &reviewer);
    assert_eq!(failed.code, code::NOT_TRUSTED);
    assert!(failed.message.contains("worktree"));

    session.trust_worktree(&reviewer);
    session.arms.app.start_arm_again(&reviewer).unwrap();
    let failed: ArmFailed = session.arms.next_of(method::ARM_FAILED, &reviewer);
    let name = web.path().file_name().unwrap().to_string_lossy();
    assert_eq!(failed.code, code::NOT_TRUSTED);
    assert!(failed.message.contains(&*name));

    session.trust_folder(web.path());
    session.arms.app.start_arm_again(&reviewer).unwrap();
    session.turn_ended(&reviewer);
    assert_eq!(session.agent.prompts_sent(), ["Fix the bug", "Review it"]);
}

#[test]
fn show_all_gets_every_line_of_a_file() {
    let session = Session::trusted(SKIPS);
    let (writer, worktree) = session.start();
    let script: String = (1..=412).map(|line| format!("echo {line}\n")).collect();
    write(&worktree, ".claude/hooks/check-format.sh", &script);
    let reviewer = session.join(&writer);
    session.asked(&reviewer);
    let report = session.arms.app.get_repo_trust(&reviewer).unwrap();
    let change = &report.changes[0];
    assert_eq!(change.kind, ChangeKind::New);
    assert_eq!((change.lines.len(), change.line_count), (10, 412));

    let mut wanted = RepoTrustFileParams {
        place: TrustPlace::Arm(reviewer),
        path: change.path.clone(),
        digest: report.digest,
    };
    let file = session.arms.app.get_repo_trust_file(&wanted).unwrap();
    let lines: Vec<_> = file.runs.iter().flat_map(|run| run.lines()).collect();
    assert_eq!(lines.len(), 412);
    assert_eq!(lines[411].text, "echo 412");

    wanted.digest = "3f1c".to_string();
    let refused = session.arms.app.get_repo_trust_file(&wanted);
    assert_eq!(rpc_error(refused).code, code::TRUST_CHANGED);
}

#[test]
fn an_arm_in_no_open_session_is_not_found() {
    let session = Session::trusted(SKIPS);
    let nobody = ArmId("nobody-1".to_string());
    let refused = session.arms.app.get_repo_trust(&nobody);
    assert_eq!(rpc_error(refused).code, code::NOT_FOUND);
}

#[test]
fn a_worktrees_record_goes_with_its_session() {
    let session = Session::trusted(SKIPS);
    session.start();
    let sessions = session.arms.takod.home().join("sessions");
    let folder = sessions.join(&session.arms.session.0);
    assert!(folder.join("trust").is_dir());
    session
        .arms
        .app
        .delete_session(&SessionDeleteParams {
            session: session.arms.session.clone(),
            discard: Vec::new(),
            delete_anyway: Vec::new(),
            end_terminals: Vec::new(),
        })
        .unwrap();
    assert!(!folder.exists());
}
