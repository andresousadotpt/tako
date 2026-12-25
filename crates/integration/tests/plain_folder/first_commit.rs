use std::fs;
use std::path::{Path, PathBuf};

use tako_integration::arms::{Arms, rpc_error};
use tako_integration::git::git;
use tako_integration::one_agent::{LOADS, NEW, TURN, listed_arm};
use tako_protocol::arm::{ArmStarted, ArmTurnEnded};
use tako_protocol::first_commit::{FirstCommit, FirstCommitParams, RepoMakeParams};
use tako_protocol::storage::RepoId;
use tako_protocol::trust::TrustState;
use tako_protocol::types::{ClientKind, SessionId};
use tako_protocol::worktree::GitFailedData;
use tako_protocol::{CallError, code, method};

use super::diff_tab::Viewer;
use super::undo::{redo, undo};
use super::{
    Course, LONG_TURN, WRITES, info, open_another_session, set_mode, start_a_long_turn,
    start_and_end_the_turn, wait_until,
};

const NAME: &str = "export GIT_AUTHOR_NAME=You GIT_AUTHOR_EMAIL=you@example.com";
const AGENT_SETTINGS: &str = ".claude/settings.json";
const READS_SETTINGS: &str = "repo_config: [.claude/settings.json]\n";

fn git_that(course: &Course, first: &str) -> PathBuf {
    let program = course.agent.home.path().join("git-in-this-test");
    let git = tako_testkit::git_with_no_settings();
    let script = format!("#!/bin/sh\n{first}\nexec '{}' \"$@\"\n", git.display());
    fs::write(&program, script).unwrap();
    set_mode(&program, 0o755);
    program
}

fn open_with_git(course: &Course, first: &str) -> Arms {
    let git = git_that(course, first);
    course
        .agent
        .open_with_config(&[course.folder.path()], |config| {
            config.app_rule = takod::app_check::AppRule::ThisProcess;
            config.git = git;
        })
}

fn look(course: &Course, arms: &Arms) -> Result<FirstCommit, CallError> {
    arms.app.first_commit(&FirstCommitParams {
        session: arms.session.clone(),
        folder: course.folder.path().to_path_buf(),
    })
}

fn make(course: &Course, arms: &Arms, revision: &str) -> Result<RepoId, CallError> {
    let params = RepoMakeParams {
        session: arms.session.clone(),
        folder: course.folder.path().to_path_buf(),
        leave_out: vec!["week-1.txt".to_string()],
        revision: revision.to_string(),
    };
    arms.app.make_a_repo(&params).map(|made| made.repo)
}

fn look_and_make(course: &Course, arms: &Arms) -> RepoId {
    let revision = look(course, arms).unwrap().revision;
    make(course, arms, &revision).unwrap()
}

fn committed(folder: &Path) -> String {
    git(folder, &["ls-tree", "-r", "--name-only", "HEAD"])
}

#[test]
fn a_plain_folder_becomes_a_repo_and_its_arm_goes_on_in_it() {
    let course = Course::new(&format!("{WRITES}{WRITES}"));
    let folder = course.folder.path();
    let arms = open_with_git(&course, NAME);
    let first = start_and_end_the_turn(&arms);
    let viewer = Viewer::of(&arms, &arms.session);
    assert!(viewer.look_at(folder).can_be_a_repo);
    let old = info(&arms).newest_repo_of(folder).cloned().unwrap();
    assert!(old.is_a_folder());

    let repo = look_and_make(&course, &arms);
    assert_eq!(
        committed(folder).lines().collect::<Vec<_>>(),
        [".gitignore", "notes.txt", "week-2/tree.txt"]
    );
    let author = git(folder, &["log", "--format=%an %ae"]);
    assert_eq!(author.trim(), "You you@example.com");
    assert!(git(folder, &["status", "--porcelain"]).is_empty());
    let shown = viewer.change_where(|shown| !shown.can_be_a_repo);
    assert_eq!(shown.repo, old);
    let info = info(&arms);
    assert_eq!(info.newest_repo_of(folder), Some(&repo));
    assert_eq!(info.repos_now().collect::<Vec<_>>(), [&repo]);

    arms.app.prompt_arm(&first, "Go on").unwrap();
    let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &first);
    assert_eq!(
        listed_arm(&arms, &first).your_folder.as_deref(),
        Some(folder)
    );
    let head = git(folder, &["rev-parse", "HEAD"]);
    arms.app.undo_in_folder(&undo(folder, &arms)).unwrap_err();
    let lose = tako_protocol::folder::FolderUndoParams {
        keep_yours: true,
        ..undo(folder, &arms)
    };
    let done = arms.app.undo_in_folder(&lose).unwrap();
    assert_eq!(done.files, ["notes.txt"]);
    assert!(!folder.join("notes.txt").exists());
    redo(folder, &arms).unwrap();
    assert!(folder.join("notes.txt").exists());
    assert_eq!(git(folder, &["rev-parse", "HEAD"]), head);
}

#[test]
fn a_new_arm_gets_a_worktree_after_the_first_commit() {
    let course = Course::new(TURN);
    let folder = course.folder.path();
    let arms = open_with_git(&course, NAME);
    let first = start_and_end_the_turn(&arms);
    let old = info(&arms).newest_repo_of(folder).cloned();
    let repo = look_and_make(&course, &arms);
    for picked in [None, Some(repo.clone()), old] {
        let arm = arms.start_in(picked, "fake", "Explain leaves");
        let started: ArmStarted = arms.next_of(method::ARM_STARTED, &arm);
        assert_ne!(started.folder, folder);
        assert!(started.folder.join("week-2/tree.txt").exists());
        assert!(!started.folder.join("week-1.txt").exists());
        let listed = listed_arm(&arms, &arm);
        assert_eq!((listed.repo, listed.your_folder), (repo.clone(), None));
        let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    }
    drop(arms);
    course
        .agent
        .write_script(&format!("{LOADS}    - expect: session/load\n{TURN}"));
    let arms = open_with_git(&course, NAME);
    arms.app.prompt_arm(&first, "Go on").unwrap();
    let started: ArmStarted = arms.next_of(method::ARM_STARTED, &first);
    assert_eq!(started.folder, folder);
    let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &first);
}

#[test]
fn every_session_of_the_folder_gets_the_repo_and_your_trust_stays() {
    let course = Course::with_profile(&format!("{LOADS}{NEW}{TURN}"), READS_SETTINGS);
    let folder = course.folder.path();
    fs::create_dir(folder.join(".claude")).unwrap();
    fs::write(folder.join(AGENT_SETTINGS), "{\"hooks\": {}}").unwrap();
    let arms = open_with_git(&course, NAME);
    let other = open_another_session(&arms, folder);
    let trust = |state: TrustState| {
        wait_until("the trust", || {
            let now = arms.app.get_repo_trust(folder).unwrap();
            (now.state == state).then_some(now)
        })
    };
    let asked = trust(TrustState::Untrusted);
    arms.app.set_repo_trust(folder, &asked.digest).unwrap();
    trust(TrustState::Trusted);

    let repo = look_and_make(&course, &arms);
    trust(TrustState::Trusted);
    let newest = |session: &SessionId| {
        let info = arms.app.get_session(session).unwrap();
        info.newest_repo_of(folder).cloned()
    };
    assert_eq!(newest(&arms.session), Some(repo.clone()));
    assert_eq!(newest(&other), Some(repo));
}

#[test]
fn a_change_after_the_card_makes_no_repo() {
    let course = Course::new(TURN);
    let arms = open_with_git(&course, NAME);
    let shown = look(&course, &arms).unwrap();
    fs::write(course.folder.path().join("new.txt"), "new").unwrap();
    let before = course.files();
    let changed = rpc_error(make(&course, &arms, &shown.revision));
    assert_eq!(changed.code, code::FIRST_COMMIT_CHANGED);
    assert_eq!(course.files(), before);
    let again = look(&course, &arms).unwrap();
    assert!(again.rows.iter().any(|row| row.path == "new.txt"));
    make(&course, &arms, &again.revision).unwrap();
}

#[test]
fn a_second_try_says_the_first_commit_is_there() {
    let course = Course::new(TURN);
    let arms = open_with_git(&course, NAME);
    let revision = look(&course, &arms).unwrap().revision;
    make(&course, &arms, &revision).unwrap();
    let before = course.files();
    let refused = rpc_error(make(&course, &arms, &revision));
    assert_eq!(refused.code, code::GIT_FAILED);
    let data: GitFailedData = refused.data_as().unwrap();
    assert!(
        data.output.ends_with("already has its first commit."),
        "{}",
        data.output
    );
    assert_eq!(course.files(), before);
}

#[test]
fn no_repo_while_an_arm_writes_and_never_later() {
    let course = Course::new(LONG_TURN);
    let arms = open_with_git(&course, NAME);
    let revision = look(&course, &arms).unwrap().revision;
    let arm = start_a_long_turn(&arms);
    let before = course.files();
    let refused = rpc_error(make(&course, &arms, &revision));
    assert_eq!(refused.code, code::ARM_BUSY, "{}", refused.message);
    assert!(refused.message.contains(&arm.0), "{}", refused.message);
    arms.app.cancel_arm(&arm).unwrap();
    let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    assert_eq!(course.files(), before);
    make(&course, &arms, &revision).unwrap();
}

#[test]
fn a_failing_git_says_why_and_leaves_no_repo() {
    let course = Course::new(TURN);
    let full = format!(
        "{NAME}\ncase \" $* \" in *\" commit-tree \"*) echo 'fatal: No space left on device' >&2; exit 128;; esac"
    );
    let arms = open_with_git(&course, &full);
    let revision = look(&course, &arms).unwrap().revision;
    let before = course.files();
    let failed = rpc_error(make(&course, &arms, &revision));
    assert_eq!(failed.code, code::GIT_FAILED);
    let data: GitFailedData = failed.data_as().unwrap();
    assert_eq!(data.output, "fatal: No space left on device");
    assert_eq!(course.files(), before);
    git_that(&course, NAME);
    make(&course, &arms, &revision).unwrap();
}

#[test]
fn no_name_in_git_says_how_to_set_it() {
    let course = Course::new(TURN);
    let arms = open_with_git(&course, "");
    let revision = look(&course, &arms).unwrap().revision;
    let before = course.files();
    let failed = rpc_error(make(&course, &arms, &revision));
    let data: GitFailedData = failed.data_as().unwrap();
    assert_eq!(data.command, None);
    for command in ["user.name", "user.email"] {
        let command = format!("git config --global {command} ");
        assert!(data.output.contains(&command), "{}", data.output);
    }
    assert_eq!(course.files(), before);
}

#[test]
fn only_the_app_makes_a_repo_and_only_of_a_folder_of_the_session() {
    let course = Course::new(TURN);
    let arms = course.open();
    let revision = look(&course, &arms).unwrap().revision;
    let refused = rpc_error(make(&course, &arms, &revision));
    assert_eq!(refused.code, code::ONLY_THE_APP);
    let cli = arms.takod.connect_as(ClientKind::Cli);
    let params = RepoMakeParams {
        session: arms.session.clone(),
        folder: course.folder.path().to_path_buf(),
        leave_out: Vec::new(),
        revision,
    };
    let refused = rpc_error(cli.make_a_repo(&params));
    assert_eq!(refused.code, code::ONLY_THE_APP);
    let inside = FirstCommitParams {
        session: arms.session.clone(),
        folder: course.folder.path().join("week-2"),
    };
    let unknown = rpc_error(arms.app.first_commit(&inside));
    assert_eq!(unknown.code, code::NOT_FOUND);
    assert!(!course.folder.path().join(".git").exists());
}
