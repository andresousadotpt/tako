use std::collections::BTreeMap;
use std::fs::{self, File};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::json;
use tako_integration::arms::{Arms, params, rpc_error};
use tako_integration::git::{git, new_repo};
use tako_integration::one_agent::{LOADS, NEW, OneAgent, TURN, listed_arm, texts};
use tako_integration::{WAIT, next_request};
use tako_protocol::agent::PermissionMode;
use tako_protocol::arm::{
    ArmFailed, ArmId, ArmStarted, ArmTurnEnded, ArmUpdate, ArmWaits, WRITES_IN_YOUR_FOLDER,
};
use tako_protocol::learner::LearnerReadParams;
use tako_protocol::session::{SessionDeleteParams, SessionInfo, WhyOnlyReads};
use tako_protocol::storage::RepoId;
use tako_protocol::types::{ClientKind, SessionId};
use tako_protocol::{Outcome, code, method};

mod diff_tab;
mod empty_clone;
mod extra;
#[cfg(all(target_os = "macos", debug_assertions))]
mod first_commit;
mod git_settings;
#[cfg(all(target_os = "macos", debug_assertions))]
mod own_cli;
#[cfg(all(target_os = "macos", debug_assertions))]
mod undo;
mod words;

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");
const WRITES: &str = "    - expect: session/prompt\n    - write: { path: notes.txt, text: \"one\" }\n    - text: Done\n    - end_turn\n";
const LONG_TURN: &str =
    "    - expect: session/prompt\n    - text: Reading\n    - wait_for_cancel\n";
const MODES: &str =
    "modes:\n    option: mode\n    read_only: { value: plan }\n    ask: { value: default }\n";
const MB: u64 = 1024 * 1024;

type Files = BTreeMap<PathBuf, Vec<u8>>;

struct Course {
    agent: OneAgent,
    folder: tempfile::TempDir,
}

impl Course {
    fn new(turns: &str) -> Course {
        Course::with_profile(&format!("{LOADS}{NEW}{turns}"), "")
    }

    fn with_profile(script: &str, extra: &str) -> Course {
        Course::with_agent(Path::new(FAKE_AGENT), script, extra)
    }

    fn with_agent(agent: &Path, script: &str, extra: &str) -> Course {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join("week-1.txt"), "one\r\ntwo\r\n").unwrap();
        fs::create_dir(folder.path().join("week-2")).unwrap();
        fs::write(folder.path().join("week-2/tree.txt"), [0xff, 0, 0xfe]).unwrap();
        Course {
            agent: OneAgent::with_profile(agent, script, extra),
            folder,
        }
    }

    fn open(&self) -> Arms {
        self.agent.open_in(&[self.folder.path()])
    }

    #[cfg(all(target_os = "macos", debug_assertions))]
    fn open_as_the_app(&self) -> Arms {
        self.agent
            .open_with_config(&[self.folder.path()], |config| {
                config.app_rule = takod::app_check::AppRule::ThisProcess;
            })
    }

    fn files(&self) -> Files {
        let mut files = Files::new();
        list(self.folder.path(), &mut files);
        files
    }

    fn copies(&self, session: &SessionId) -> PathBuf {
        let session = self.agent.home.path().join("sessions").join(&session.0);
        session.join("copies")
    }

    fn wait_for_the_first_copy(&self, arms: &Arms) -> PathBuf {
        let copies = self.copies(&arms.session);
        wait_until("the first copy", || saved_store(&copies))
    }
}

fn list(folder: &Path, files: &mut Files) {
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files.insert(path.clone(), Vec::new());
            list(&path, files);
        } else {
            files.insert(path.clone(), fs::read(&path).unwrap());
        }
    }
}

fn saved_store(copies: &Path) -> Option<PathBuf> {
    let is_ready = |store: &PathBuf| {
        let name = store.file_name().unwrap_or_default();
        !name.to_string_lossy().starts_with("new-")
    };
    let store = fs::read_dir(copies)
        .ok()?
        .filter_map(|entry| Some(entry.ok()?.path()))
        .find(is_ready)?;
    let refs = git(&store, &["for-each-ref"]);
    (!refs.is_empty()).then_some(store)
}

fn wait_until<T>(what: &str, mut found: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + WAIT;
    loop {
        if let Some(found) = found() {
            return found;
        }
        assert!(Instant::now() < deadline, "no {what} in time");
        thread::sleep(Duration::from_millis(20));
    }
}

fn start_and_end_the_turn(arms: &Arms) -> ArmId {
    let arm = arms.start("fake", "Explain trees");
    let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    arm
}

fn start_a_long_turn(arms: &Arms) -> ArmId {
    let arm = arms.start("fake", "Explain trees");
    hears_reading(arms, &arm);
    arm
}

fn hears_reading(arms: &Arms, arm: &ArmId) {
    arms.next_where(|notification| {
        notification.method == method::ARM_UPDATE && {
            let update: ArmUpdate = params(notification);
            update.arm == *arm && update.update["content"]["text"] == "Reading"
        }
    });
}

fn waits_for(arms: &Arms, arm: &ArmId) -> Option<ArmId> {
    let waits: ArmWaits = arms.next_of(method::ARM_WAITS, arm);
    waits.waits_for
}

fn history(arms: &Arms, arm: &ArmId) -> Vec<String> {
    texts(&arms.app.arm_history(arm).unwrap().updates)
}

fn info(arms: &Arms) -> SessionInfo {
    arms.app.get_session(&arms.session).unwrap()
}

fn repo_of(arms: &Arms, folder: &Path) -> Option<RepoId> {
    let repo = wait_until("repo ID", || {
        let repos = info(arms).repos;
        repos.into_iter().find(|repo| repo.folder == folder)
    });
    Some(repo.repo)
}

fn open_another_session(arms: &Arms, folder: &Path) -> SessionId {
    let test = arms.takod.connect_as(ClientKind::Test);
    let folders = vec![folder.to_path_buf()];
    let opening = thread::spawn(move || test.open_new_session(folders, None).unwrap().session);
    let show = next_request(&arms.app);
    arms.app
        .respond(show.id, Outcome::Success(json!({})))
        .unwrap();
    opening.join().unwrap()
}

fn delete(arms: &Arms) {
    let params = SessionDeleteParams {
        session: arms.session.clone(),
        discard: Vec::new(),
        delete_anyway: Vec::new(),
        end_terminals: Vec::new(),
    };
    arms.app.delete_session(&params).unwrap();
}

fn set_mode(folder: &Path, mode: u32) {
    fs::set_permissions(folder, fs::Permissions::from_mode(mode)).unwrap();
}

#[test]
fn what_an_arm_writes_in_your_folder_is_a_black_box_until_you_read_it() {
    let course = Course::new(WRITES);
    let arms = course.open();
    start_and_end_the_turn(&arms);
    let boxes = arms.app.learner_debt().unwrap().black_boxes;
    let [notes] = boxes.as_slice() else {
        panic!("{boxes:?}");
    };
    assert_eq!((notes.path.as_str(), notes.times), ("notes.txt", 1));
    let read = LearnerReadParams {
        session: arms.session.clone(),
        repo: notes.repo.clone(),
        path: notes.path.clone(),
    };
    arms.app.learner_read(&read).unwrap();
    assert!(arms.app.learner_debt().unwrap().black_boxes.is_empty());
}

#[test]
fn an_arm_writes_in_the_folder_itself_and_says_so_once() {
    let course = Course::new(&format!("{WRITES}{TURN}"));
    let arms = course.open();
    let arm = arms.start("fake", "Explain trees");
    let started: ArmStarted = arms.next_of(method::ARM_STARTED, &arm);
    let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    assert_eq!(started.folder, course.folder.path());
    let written = fs::read_to_string(course.folder.path().join("notes.txt"));
    assert_eq!(written.unwrap(), "one");
    arms.app.prompt_arm(&arm, "Go on").unwrap();
    let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    assert_eq!(
        history(&arms, &arm),
        [
            "Explain trees",
            WRITES_IN_YOUR_FOLDER,
            "Done",
            "Go on",
            "Done"
        ]
    );
    let listed = listed_arm(&arms, &arm);
    assert_eq!(listed.your_folder.as_deref(), Some(course.folder.path()));
    assert_eq!((listed.worktree, listed.branch), (None, None));
    assert!(!course.agent.home.path().join("worktrees").exists());
}

#[test]
fn a_plain_folder_starts_in_ask() {
    let course = Course::new(TURN);
    let info = info(&course.open());
    assert_eq!(info.mode, PermissionMode::Ask);
    assert_eq!(info.only_reads, None);
}

#[test]
fn a_turn_with_no_change_adds_nothing_to_the_folder() {
    let course = Course::new(TURN);
    let before = course.files();
    start_and_end_the_turn(&course.open());
    assert_eq!(course.files(), before);
}

#[test]
fn a_repo_with_no_commit_stays_as_it_is() {
    let mut course = Course::new(TURN);
    course.folder = new_repo();
    let before = course.files();
    let arms = course.open();
    let arm = start_and_end_the_turn(&arms);
    assert_eq!(course.files(), before);
    let listed = listed_arm(&arms, &arm);
    assert_eq!(listed.your_folder.as_deref(), Some(course.folder.path()));
}

#[test]
fn a_deleted_session_takes_its_copies_and_leaves_the_folder() {
    let course = Course::new(WRITES);
    let arms = course.open();
    start_and_end_the_turn(&arms);
    course.wait_for_the_first_copy(&arms);
    let before = course.files();
    delete(&arms);
    assert_eq!(course.files(), before);
    assert!(!course.copies(&arms.session).exists());
}

#[test]
fn an_arm_stopped_in_the_middle_of_a_turn_leaves_the_folder() {
    let course = Course::new(LONG_TURN);
    let before = course.files();
    let arms = course.open();
    let arm = start_a_long_turn(&arms);
    arms.app.stop_arm(&arm).unwrap();
    assert_eq!(course.files(), before);
    delete(&arms);
    assert_eq!(course.files(), before);
    assert!(!course.copies(&arms.session).exists());
}

#[test]
fn arms_in_a_folder_and_in_one_inside_it_write_one_at_a_time() {
    let course = Course::new(LONG_TURN);
    let inside = course.folder.path().join("week-2");
    let arms = course.agent.open_in(&[course.folder.path(), &inside]);
    let first = start_a_long_turn(&arms);
    let second = arms.start_in(repo_of(&arms, &inside), "fake", "Explain leaves");
    assert_eq!(waits_for(&arms, &second), Some(first.clone()));
    assert_eq!(listed_arm(&arms, &second).waits_for.as_ref(), Some(&first));
    assert_eq!(course.agent.prompts_sent(), ["Explain trees"]);
    arms.app.cancel_arm(&first).unwrap();
    assert_eq!(waits_for(&arms, &second), None);
    hears_reading(&arms, &second);
    assert_eq!(listed_arm(&arms, &second).waits_for, None);
    let sent = course.agent.prompts_sent();
    assert_eq!(sent, ["Explain trees", "Explain leaves"]);
}

#[test]
fn an_arm_waits_for_an_arm_of_another_session() {
    let course = Course::new(LONG_TURN);
    let arms = course.open();
    let first = start_a_long_turn(&arms);
    let mut other = arms.params(None, "fake", "Explain leaves");
    other.session = open_another_session(&arms, course.folder.path());
    let second = arms.app.start_arm(&other).unwrap().arm;
    assert_eq!(waits_for(&arms, &second), Some(first.clone()));
    arms.app.stop_arm(&first).unwrap();
    assert_eq!(waits_for(&arms, &second), None);
    hears_reading(&arms, &second);
}

#[test]
fn a_waiting_arm_you_cancel_never_gets_its_prompt() {
    let course = Course::new(LONG_TURN);
    let arms = course.open();
    start_a_long_turn(&arms);
    let second = arms.start("fake", "Explain leaves");
    assert!(waits_for(&arms, &second).is_some());
    arms.app.cancel_arm(&second).unwrap();
    let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &second);
    assert_eq!(listed_arm(&arms, &second).waits_for, None);
    assert_eq!(course.agent.prompts_sent(), ["Explain trees"]);
}

#[test]
fn a_read_only_arm_doesnt_wait() {
    let script = |value: &str| {
        format!(
            "{LOADS}    - expect:\n          method: session/new\n          reply:\n              configOptions:\n                  - {{ id: mode, name: Mode, type: select, currentValue: other, options: [{{ value: plan, name: Plan }}, {{ value: default, name: Default }}] }}\n    - expect:\n          method: session/set_config_option\n          params: {{ configId: mode, value: {value} }}\n{LONG_TURN}"
        )
    };
    let course = Course::with_profile(&script("default"), MODES);
    let arms = course.open();
    start_a_long_turn(&arms);
    course.agent.write_script(&script("plan"));
    arms.app
        .set_session_mode(&arms.session, PermissionMode::ReadOnly)
        .unwrap();
    let reader = start_a_long_turn(&arms);
    assert_eq!(history(&arms, &reader), ["Explain trees", "Reading"]);
}

#[test]
fn arms_only_read_a_folder_that_holds_too_much() {
    let course = Course::new(TURN);
    for name in 0..103 {
        let file = File::create(course.folder.path().join(format!("{name}.bin"))).unwrap();
        file.set_len(10 * MB).unwrap();
    }
    let arms = course.open();
    let only_reads = wait_until("only_reads", || info(&arms).only_reads);
    assert_eq!(only_reads.why, WhyOnlyReads::HoldsTooMuch);
    assert_eq!(only_reads.folder, course.folder.path());
    assert_eq!(info(&arms).mode, PermissionMode::ReadOnly);
    let refused = arms
        .app
        .set_session_mode(&arms.session, PermissionMode::AcceptEdits);
    assert_eq!(rpc_error(refused).code, code::MODE_NOT_OFFERED);
    let arm = arms.start("fake", "Explain trees");
    let failed: ArmFailed = arms.next_of(method::ARM_TURN_FAILED, &arm);
    assert_eq!(failed.message, "fake doesn't offer the mode Read only.");
    assert!(course.agent.prompts_sent().is_empty());
}

#[test]
fn a_turn_with_no_copy_waits_until_you_try_again() {
    let course = Course::new(WRITES);
    let arms = course.open();
    let store = course.wait_for_the_first_copy(&arms);
    fs::write(course.folder.path().join("week-3.txt"), "three").unwrap();
    set_mode(&store.join("objects"), 0o555);
    let arm = arms.start("fake", "Explain trees");
    let failed: ArmFailed = arms.next_of(method::ARM_TURN_FAILED, &arm);
    set_mode(&store.join("objects"), 0o755);
    let name = course.folder.path().file_name().unwrap().to_string_lossy();
    let start = format!("tako couldn't save a copy of {name}: ");
    assert_eq!(failed.code, code::CANT_SAVE_A_COPY);
    assert!(failed.message.starts_with(&start), "{}", failed.message);
    assert!(listed_arm(&arms, &arm).prompt_waits);
    assert!(course.agent.prompts_sent().is_empty());
    arms.app.start_arm_again(&arm).unwrap();
    let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    assert_eq!(course.agent.prompts_sent(), ["Explain trees"]);
    assert!(!listed_arm(&arms, &arm).prompt_waits);
}

#[test]
fn an_arm_goes_on_in_the_folder_after_takod_starts_again() {
    let course = Course::new(TURN);
    let arms = course.open();
    let arm = start_and_end_the_turn(&arms);
    drop(arms);
    git(course.folder.path(), &["init", "--quiet"]);
    git(course.folder.path(), &["add", "."]);
    git(course.folder.path(), &["commit", "--quiet", "-m", "First"]);
    course
        .agent
        .write_script(&format!("{LOADS}    - expect: session/load\n{TURN}"));
    let arms = course.open();
    arms.app.prompt_arm(&arm, "Go on").unwrap();
    let started: ArmStarted = arms.next_of(method::ARM_STARTED, &arm);
    let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    assert_eq!(started.folder, course.folder.path());
}

#[test]
fn a_second_arm_in_the_session_says_nothing_about_copies() {
    let course = Course::new(TURN);
    let arms = course.open();
    start_and_end_the_turn(&arms);
    let second = start_and_end_the_turn(&arms);
    assert_eq!(history(&arms, &second), ["Explain trees", "Done"]);
}
