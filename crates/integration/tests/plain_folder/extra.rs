use std::fs::{self, File};
use std::path::Path;

use tako_integration::arms::Arms;
use tako_integration::git::git;
use tako_integration::one_agent::{NEW, TURN, listed_arm};
use tako_protocol::agent::PermissionMode;
use tako_protocol::arm::{ArmFailed, ArmId, ArmTurnEnded, WRITES_IN_YOUR_FOLDER};
use tako_protocol::session::WhyOnlyReads;
use tako_protocol::{code, method};

use super::{
    Course, LONG_TURN, MB, MODES, hears_reading, history, info, repo_of, set_mode, wait_until,
    waits_for,
};

const TAKES_EXTRA_FOLDERS: &str = "steps:\n    - expect:\n          method: initialize\n          reply: { agentCapabilities: { loadSession: true, sessionCapabilities: { additionalDirectories: {} } } }\n";

fn course(turns: &str) -> Course {
    Course::with_profile(&format!("{TAKES_EXTRA_FOLDERS}{NEW}{turns}"), "")
}

fn open_with_the_repo(course: &Course) -> Arms {
    course.agent.open_with(&[course.folder.path()])
}

fn start_in(arms: &Arms, folder: &Path, prompt: &str) -> ArmId {
    arms.start_in(repo_of(arms, folder), "fake", prompt)
}

fn start_a_long_turn_in(arms: &Arms, folder: &Path) -> ArmId {
    let arm = start_in(arms, folder, "Explain trees");
    hears_reading(arms, &arm);
    arm
}

fn write_in(folder: &Path, name: &str) -> String {
    let path = folder.join(name);
    format!(
        "    - expect: session/prompt\n    - write: {{ path: \"{}\", text: \"one\" }}\n    - text: Done\n    - end_turn\n",
        path.display()
    )
}

fn turn_ends(arms: &Arms, arm: &ArmId) {
    let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, arm);
}

fn saves_of(store: &Path) -> Vec<String> {
    let commits = git(store, &["rev-list", "--all", "--reverse"]);
    commits
        .lines()
        .map(|commit| git(store, &["ls-tree", "-r", "--name-only", commit]))
        .collect()
}

#[test]
fn an_arm_in_a_worktree_waits_for_the_arm_in_your_other_folder() {
    let course = course(LONG_TURN);
    let arms = open_with_the_repo(&course);
    let first = start_a_long_turn_in(&arms, course.folder.path());
    let second = start_in(&arms, course.agent.repo.path(), "Explain leaves");
    assert_eq!(waits_for(&arms, &second), Some(first.clone()));
    assert_eq!(course.agent.prompts_sent(), ["Explain trees"]);
    arms.app.cancel_arm(&first).unwrap();
    assert_eq!(waits_for(&arms, &second), None);
    hears_reading(&arms, &second);
}

#[test]
fn arms_in_two_plain_folders_that_hold_both_write_one_at_a_time() {
    let course = course(LONG_TURN);
    let notes = tempfile::tempdir().unwrap();
    let arms = course.agent.open_in(&[course.folder.path(), notes.path()]);
    let first = start_a_long_turn_in(&arms, course.folder.path());
    let second = start_in(&arms, notes.path(), "Explain leaves");
    assert_eq!(waits_for(&arms, &second), Some(first.clone()));
    arms.app.cancel_arm(&first).unwrap();
    assert_eq!(waits_for(&arms, &second), None);
    hears_reading(&arms, &second);
}

#[test]
fn a_change_in_your_other_folder_has_a_copy_from_before_and_after() {
    let course = course("");
    let write = write_in(course.folder.path(), "notes.txt");
    course
        .agent
        .write_script(&format!("{TAKES_EXTRA_FOLDERS}{NEW}{TURN}{write}{write}"));
    let arms = open_with_the_repo(&course);
    let store = course.wait_for_the_first_copy(&arms);
    fs::write(course.folder.path().join("yours.txt"), "yours").unwrap();
    let arm = start_in(&arms, course.agent.repo.path(), "Read it");
    turn_ends(&arms, &arm);
    assert_eq!(history(&arms, &arm), ["Read it", "Done"]);
    for prompt in ["Change it", "Go on"] {
        arms.app.prompt_arm(&arm, prompt).unwrap();
        turn_ends(&arms, &arm);
    }
    let saves = saves_of(&store);
    let has = |save: &str, name: &str| save.lines().any(|line| line == name);
    assert_eq!(saves.len(), 3);
    assert!(has(&saves[1], "yours.txt") && !has(&saves[1], "notes.txt"));
    assert!(has(&saves[2], "notes.txt"));
    assert_eq!(
        history(&arms, &arm),
        [
            "Read it",
            "Done",
            "Change it",
            "Done",
            WRITES_IN_YOUR_FOLDER,
            "Go on",
            "Done"
        ]
    );
}

#[test]
fn an_agent_that_takes_no_other_folders_doesnt_wait_for_them() {
    let course = Course::new(LONG_TURN);
    let arms = open_with_the_repo(&course);
    start_a_long_turn_in(&arms, course.folder.path());
    let second = start_a_long_turn_in(&arms, course.agent.repo.path());
    assert_eq!(listed_arm(&arms, &second).waits_for, None);
}

#[test]
fn a_folder_you_add_later_counts_when_the_arm_gets_it() {
    let course = course(&format!("{TURN}{LONG_TURN}"));
    let arms = course.agent.open();
    let early = start_in(&arms, course.agent.repo.path(), "Explain trees");
    turn_ends(&arms, &early);
    arms.app
        .add_folder(&arms.session, course.folder.path().to_path_buf())
        .unwrap();
    course
        .agent
        .write_script(&format!("{TAKES_EXTRA_FOLDERS}{NEW}{LONG_TURN}"));
    let first = start_a_long_turn_in(&arms, course.folder.path());
    arms.app.prompt_arm(&early, "Go on").unwrap();
    hears_reading(&arms, &early);
    let late = start_in(&arms, course.agent.repo.path(), "Explain leaves");
    assert_eq!(waits_for(&arms, &late), Some(first));
}

#[test]
fn a_read_only_arm_in_a_worktree_doesnt_wait_for_your_other_folder() {
    let script = |value: &str| {
        format!(
            "{TAKES_EXTRA_FOLDERS}    - expect:\n          method: session/new\n          reply:\n              configOptions:\n                  - {{ id: mode, name: Mode, type: select, currentValue: other, options: [{{ value: plan, name: Plan }}, {{ value: default, name: Default }}] }}\n    - expect:\n          method: session/set_config_option\n          params: {{ configId: mode, value: {value} }}\n{LONG_TURN}"
        )
    };
    let course = Course::with_profile(&script("default"), MODES);
    let arms = open_with_the_repo(&course);
    start_a_long_turn_in(&arms, course.folder.path());
    course.agent.write_script(&script("plan"));
    arms.app
        .set_session_mode(&arms.session, PermissionMode::ReadOnly)
        .unwrap();
    let reader = start_a_long_turn_in(&arms, course.agent.repo.path());
    assert_eq!(listed_arm(&arms, &reader).waits_for, None);
}

#[test]
fn an_arm_in_a_worktree_only_reads_when_your_other_folder_holds_too_much() {
    let course = course(TURN);
    for name in 0..103 {
        let file = File::create(course.folder.path().join(format!("{name}.bin"))).unwrap();
        file.set_len(10 * MB).unwrap();
    }
    let arms = open_with_the_repo(&course);
    let only_reads = wait_until("only_reads", || info(&arms).only_reads);
    assert_eq!(only_reads.why, WhyOnlyReads::HoldsTooMuch);
    let arm = start_in(&arms, course.agent.repo.path(), "Explain trees");
    let failed: ArmFailed = arms.next_of(method::ARM_TURN_FAILED, &arm);
    assert_eq!(failed.message, "fake doesn't offer the mode Read only.");
    assert!(course.agent.prompts_sent().is_empty());
}

#[test]
fn a_turn_waits_when_your_other_folder_has_no_copy() {
    let course = course(TURN);
    let arms = open_with_the_repo(&course);
    let store = course.wait_for_the_first_copy(&arms);
    fs::write(course.folder.path().join("week-3.txt"), "three").unwrap();
    set_mode(&store.join("objects"), 0o555);
    let arm = start_in(&arms, course.agent.repo.path(), "Explain trees");
    let failed: ArmFailed = arms.next_of(method::ARM_TURN_FAILED, &arm);
    set_mode(&store.join("objects"), 0o755);
    let name = course.folder.path().file_name().unwrap().to_string_lossy();
    let start = format!("tako couldn't save a copy of {name}: ");
    assert_eq!(failed.code, code::CANT_SAVE_A_COPY);
    assert!(failed.message.starts_with(&start), "{}", failed.message);
    assert!(course.agent.prompts_sent().is_empty());
    arms.app.start_arm_again(&arm).unwrap();
    turn_ends(&arms, &arm);
    assert_eq!(course.agent.prompts_sent(), ["Explain trees"]);
}

#[test]
fn an_agent_never_gets_a_folder_that_tako_cant_identify() {
    let course = course(TURN);
    let arms = open_with_the_repo(&course);
    course.wait_for_the_first_copy(&arms);
    fs::remove_dir_all(course.folder.path()).unwrap();
    let arm = start_in(&arms, course.agent.repo.path(), "Explain trees");
    turn_ends(&arms, &arm);
    let requests = course.agent.requests();
    let new = requests.iter().find(|sent| sent["method"] == "session/new");
    let others = &new.unwrap()["params"]["additionalDirectories"];
    assert!(others.as_array().is_none_or(Vec::is_empty), "{others}");
}
