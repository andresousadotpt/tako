use std::fs;
use std::path::{Path, PathBuf};

use tako_integration::arms::{Arms, rpc_error};
use tako_integration::git::git;
use tako_integration::one_agent::{NEW, TURN};
use tako_protocol::arm::{ArmFailed, ArmId, ArmTurnEnded};
use tako_protocol::method;

use super::{Course, repo_of, start_and_end_the_turn, wait_until};

const TAKES_EXTRA_FOLDERS: &str = "steps:\n    - expect:\n          method: initialize\n          reply: { agentCapabilities: { loadSession: true, sessionCapabilities: { additionalDirectories: {} } } }\n";

fn list_of(course: &Course) -> PathBuf {
    course.agent.home.path().join("arm-folders.yaml")
}

fn is_listed(course: &Course, folder: &Path) -> bool {
    let real = folder.canonicalize().unwrap();
    let list = fs::read_to_string(list_of(course)).unwrap_or_default();
    list.lines()
        .any(|line| line.ends_with(&*real.to_string_lossy()))
}

fn mark(course: &Course) -> PathBuf {
    course.agent.home.path().join("ran")
}

fn make_a_repo_with_a_filter(course: &Course) {
    let folder = course.folder.path();
    let command = format!("touch '{}'; cat", mark(course).display());
    git(folder, &["init", "--quiet"]);
    fs::write(folder.join(".gitattributes"), "*.txt filter=planted\n").unwrap();
    git(folder, &["add", "."]);
    git(folder, &["commit", "--quiet", "-m", "First"]);
    git(folder, &["config", "filter.planted.clean", &command]);
    git(folder, &["config", "filter.planted.smudge", &command]);
}

fn make_a_repo_of_yours(course: &Course) -> PathBuf {
    let repo = course.folder.path().join("api");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "--quiet"]);
    fs::write(repo.join("a.txt"), "one\n").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "--quiet", "-m", "First"]);
    git(&repo, &["config", "core.hooksPath", ".husky"]);
    repo
}

fn turn_ends(arms: &Arms, arm: &ArmId) {
    let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, arm);
}

#[test]
fn takod_runs_no_filter_an_arm_set_in_your_folder() {
    let course = Course::new(TURN);
    let arms = course.open();
    start_and_end_the_turn(&arms);
    assert!(is_listed(&course, course.folder.path()));
    make_a_repo_with_a_filter(&course);
    let params = arms.params(None, "fake", "Go on");
    let error = rpc_error(arms.app.start_arm(&params));
    let config = "filter.planted.clean";
    assert!(error.message.contains(config), "{}", error.message);
    assert!(!mark(&course).exists());
    git(
        course.folder.path(),
        &["config", "--remove-section", "filter.planted"],
    );
    let arm = arms.start("fake", "Go on");
    turn_ends(&arms, &arm);
    assert!(super::listed_arm(&arms, &arm).worktree.is_some());
}

#[test]
fn a_repo_in_your_folder_keeps_the_settings_it_had_before_the_arm() {
    let course = Course::new(TURN);
    let repo = make_a_repo_of_yours(&course);
    let arms = course.agent.open_in(&[course.folder.path(), &repo]);
    let folder = repo_of(&arms, course.folder.path());
    let api = repo_of(&arms, &repo);
    let arm = arms.start_in(folder, "fake", "Explain trees");
    turn_ends(&arms, &arm);
    assert!(is_listed(&course, course.folder.path()));
    assert!(
        !fs::read_to_string(list_of(&course))
            .unwrap()
            .contains(".husky")
    );
    let arm = arms.start_in(api.clone(), "fake", "Go on");
    turn_ends(&arms, &arm);
    assert!(super::listed_arm(&arms, &arm).worktree.is_some());
    git(&repo, &["config", "core.hooksPath", ".other"]);
    let error = rpc_error(arms.app.start_arm(&arms.params(api, "fake", "Go on")));
    assert!(
        error.message.contains("core.hookspath"),
        "{}",
        error.message
    );
}

#[test]
fn a_repo_in_your_folder_keeps_its_settings_after_a_restart_before_the_first_arm() {
    let course = Course::new(TURN);
    let repo = make_a_repo_of_yours(&course);
    let folders = [course.folder.path(), &*repo];
    let before = course.agent.open_in(&folders);
    let session = before.session.clone();
    wait_until("repo of the folder in the session file", || {
        let saved = course.agent.saved(&before);
        saved.contains("repo: folder/").then_some(())
    });
    drop(before);
    let arms = course.agent.open_in(&folders);
    assert_eq!(arms.session, session);
    assert!(!is_listed(&course, course.folder.path()));
    let folder = repo_of(&arms, course.folder.path());
    let arm = arms.start_in(folder, "fake", "Explain trees");
    turn_ends(&arms, &arm);
    assert!(is_listed(&course, course.folder.path()));
    let arm = arms.start_in(repo_of(&arms, &repo), "fake", "Go on");
    turn_ends(&arms, &arm);
    assert!(super::listed_arm(&arms, &arm).worktree.is_some());
}

#[test]
fn another_folder_an_arm_gets_is_on_the_list_too() {
    let course = Course::with_profile(&format!("{TAKES_EXTRA_FOLDERS}{NEW}{TURN}"), "");
    let arms = course.agent.open_with(&[course.folder.path()]);
    let repo = course.agent.repo.path();
    let arm = arms.start_in(repo_of(&arms, repo), "fake", "Read it");
    turn_ends(&arms, &arm);
    assert!(is_listed(&course, course.folder.path()));
    assert!(!is_listed(&course, repo));
}

#[test]
fn the_folders_of_older_sessions_are_added_when_takod_starts() {
    let course = Course::new(TURN);
    let arms = course.open();
    start_and_end_the_turn(&arms);
    drop(arms);
    fs::remove_file(list_of(&course)).unwrap();
    let _arms = course.open();
    assert!(is_listed(&course, course.folder.path()));
}

#[test]
fn no_arm_starts_in_a_folder_takod_cant_list() {
    let course = Course::new(TURN);
    let arms = course.open();
    let repo = repo_of(&arms, course.folder.path());
    fs::write(list_of(&course), "folders: [").unwrap();
    let params = arms.params(repo, "fake", "Explain trees");
    match arms.app.start_arm(&params) {
        Err(_) => {}
        Ok(started) => {
            let failed: ArmFailed = arms.next_of(method::ARM_FAILED, &started.arm);
            assert!(failed.message.contains("arm-folders.yaml"));
        }
    }
    assert!(course.agent.prompts_sent().is_empty());
}
