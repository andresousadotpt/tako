use std::fs;
use std::path::Path;

use tako_integration::arms::Arms;
use tako_integration::git::{git, new_repo};
use tako_integration::one_agent::{LOADS, NEW, TURN, listed_arm};
use tako_protocol::agent::PermissionMode;
use tako_protocol::arm::{ArmId, ArmStarted, ArmTurnEnded, WRITES_IN_YOUR_FOLDER};
use tako_protocol::method;

use super::{Course, WRITES, history, info, repo_of, start_and_end_the_turn};

const REPO: &str = "example.com/acme/course";

fn empty_clone(turns: &str) -> Course {
    let mut course = Course::new(turns);
    course.folder = new_repo();
    let url = format!("https://{REPO}");
    git(course.folder.path(), &["remote", "add", "origin", &url]);
    course
}

fn make_the_first_commit(folder: &Path) {
    fs::write(folder.join("week-1.txt"), "one\n").unwrap();
    git(folder, &["add", "."]);
    git(folder, &["commit", "--quiet", "-m", "First"]);
}

fn go_on(arms: &Arms, arm: &ArmId) -> ArmStarted {
    arms.app.prompt_arm(arm, "Go on").unwrap();
    let started = arms.next_of(method::ARM_STARTED, arm);
    let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, arm);
    started
}

#[test]
fn an_arm_works_right_in_a_clone_with_no_commit() {
    let clone = empty_clone(WRITES);
    let arms = clone.open();
    assert_eq!(info(&arms).mode, PermissionMode::Ask);
    let arm = start_and_end_the_turn(&arms);
    let listed = listed_arm(&arms, &arm);
    assert_eq!(listed.your_folder.as_deref(), Some(clone.folder.path()));
    assert_eq!(listed.repo.0, REPO);
    assert_eq!(repo_of(&arms, clone.folder.path()), Some(listed.repo));
    assert!(clone.folder.path().join("notes.txt").is_file());
    assert!(history(&arms, &arm).contains(&WRITES_IN_YOUR_FOLDER.to_string()));
    clone.wait_for_the_first_copy(&arms);
}

#[test]
fn after_the_first_commit_only_a_new_arm_gets_a_worktree() {
    let clone = empty_clone(TURN);
    let arms = clone.open();
    let first = start_and_end_the_turn(&arms);
    drop(arms);
    make_the_first_commit(clone.folder.path());
    let loads = format!("{LOADS}    - expect: session/load\n{TURN}");
    clone.agent.write_script(&loads);
    let arms = clone.open();
    assert_eq!(go_on(&arms, &first).folder, clone.folder.path());
    clone.agent.write_script(&format!("{LOADS}{NEW}{TURN}"));
    let second = start_and_end_the_turn(&arms);
    let listed = listed_arm(&arms, &second);
    assert_eq!(listed.your_folder, None);
    assert!(listed.worktree.unwrap().ends_with("fake-2"));
}
