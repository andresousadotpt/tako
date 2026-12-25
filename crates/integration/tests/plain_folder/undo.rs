use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;

use tako_integration::arms::{Arms, rpc_error};
use tako_integration::one_agent::{LOADS, NEW, TURN};
use tako_protocol::arm::ArmTurnEnded;
use tako_protocol::folder::{
    FolderRedoParams, FolderUndoParams, NotPutBack, PutBack, WhyNotPutBack, YourChangesData,
};
use tako_protocol::types::ClientKind;
use tako_protocol::{CallError, code, method};

use super::diff_tab::Viewer;
use super::{
    Course, LONG_TURN, WRITES, hears_reading, open_another_session, set_mode,
    start_and_end_the_turn,
};

mod your_changes;

const CHANGES_THREE: &str = "    - expect: session/prompt\n    - write: { path: notes.txt, text: \"one\" }\n    - write: { path: week-1.txt, text: \"arm\" }\n    - write: { path: week-2/tree.txt, text: \"arm\" }\n    - text: Done\n    - end_turn\n";

pub fn undo(folder: &Path, arms: &Arms) -> FolderUndoParams {
    FolderUndoParams {
        session: arms.session.clone(),
        folder: folder.to_path_buf(),
        paths: None,
        lose_yours: None,
        keep_yours: false,
    }
}

pub fn redo(folder: &Path, arms: &Arms) -> Result<PutBack, CallError> {
    arms.app.redo_in_folder(&FolderRedoParams {
        session: arms.session.clone(),
        folder: folder.to_path_buf(),
    })
}

pub fn asked(result: Result<PutBack, CallError>) -> YourChangesData {
    let error = rpc_error(result);
    assert_eq!(error.code, code::YOUR_CHANGES, "{}", error.message);
    error.data_as().unwrap()
}

#[test]
fn undo_all_and_redo_change_the_folder_and_the_diff_tab() {
    let course = Course::new(CHANGES_THREE);
    let folder = course.folder.path();
    let before = course.files();
    let arms = course.open_as_the_app();
    start_and_end_the_turn(&arms);
    let after_the_arm = course.files();
    let viewer = Viewer::of(&arms, &arms.session);
    assert!(!viewer.look_at(folder).can_redo);

    let done = arms.app.undo_in_folder(&undo(folder, &arms)).unwrap();
    assert_eq!(done.files, ["notes.txt", "week-1.txt", "week-2/tree.txt"]);
    assert_eq!(done.not_put_back, []);
    assert_eq!(course.files(), before);
    let told = viewer.change_where(|shown| shown.files.is_empty());
    assert!(told.can_redo);

    redo(folder, &arms).unwrap();
    assert_eq!(course.files(), after_the_arm);
    viewer.change_where(|shown| shown.files.len() == 3 && !shown.can_redo);
    assert_eq!(rpc_error(redo(folder, &arms)).code, code::INVALID_REQUEST);
}

#[test]
fn your_change_asks_first_and_counts_again_at_the_click() {
    let course = Course::new(CHANGES_THREE);
    let folder = course.folder.path();
    let arms = course.open_as_the_app();
    let arm = start_and_end_the_turn(&arms);
    fs::write(folder.join("week-1.txt"), "yours").unwrap();

    let one = FolderUndoParams {
        paths: Some(vec!["notes.txt".to_string()]),
        ..undo(folder, &arms)
    };
    assert_eq!(arms.app.undo_in_folder(&one).unwrap().files, ["notes.txt"]);

    let question = asked(arms.app.undo_in_folder(&undo(folder, &arms)));
    assert_eq!(question.files, ["week-1.txt"]);
    assert_eq!(question.after, Some(arm));

    fs::write(folder.join("week-1.txt"), "yours, later").unwrap();
    let lose = |question: &YourChangesData| FolderUndoParams {
        lose_yours: question.revision.clone(),
        ..undo(folder, &arms)
    };
    let again = asked(arms.app.undo_in_folder(&lose(&question)));
    let text = || fs::read_to_string(folder.join("week-1.txt")).unwrap();
    assert_eq!(text(), "yours, later");

    let keep = FolderUndoParams {
        keep_yours: true,
        ..lose(&again)
    };
    let kept = arms.app.undo_in_folder(&keep).unwrap();
    assert_eq!(kept.files, ["week-2/tree.txt"]);
    assert_eq!(text(), "yours, later");

    let done = arms.app.undo_in_folder(&lose(&again)).unwrap();
    assert_eq!(done.files, ["week-1.txt"]);
    assert_eq!(text(), "one\r\ntwo\r\n");
    redo(folder, &arms).unwrap();
    assert_eq!(text(), "yours, later");
}

#[test]
fn a_change_after_an_undo_ends_redo() {
    let course = Course::new(CHANGES_THREE);
    let folder = course.folder.path();
    let arms = course.open_as_the_app();
    start_and_end_the_turn(&arms);
    let viewer = Viewer::of(&arms, &arms.session);
    viewer.look();
    viewer.settle();
    arms.app.undo_in_folder(&undo(folder, &arms)).unwrap();
    viewer.change_where(|shown| shown.can_redo);
    fs::write(folder.join("yours.txt"), "yours").unwrap();
    viewer.change_where(|shown| !shown.can_redo && shown.files.len() == 1);
    fs::remove_file(folder.join("yours.txt")).unwrap();
    viewer.change_where(|shown| !shown.can_redo && shown.files.is_empty());
    assert_eq!(rpc_error(redo(folder, &arms)).code, code::INVALID_REQUEST);
}

#[test]
fn redo_with_a_change_nobody_saw_yet_is_refused() {
    let course = Course::new(CHANGES_THREE);
    let folder = course.folder.path();
    let arms = course.open_as_the_app();
    start_and_end_the_turn(&arms);
    arms.app.undo_in_folder(&undo(folder, &arms)).unwrap();
    fs::write(folder.join("week-1.txt"), "yours").unwrap();
    assert_eq!(asked(redo(folder, &arms)).files, ["week-1.txt"]);
    let text = fs::read_to_string(folder.join("week-1.txt"));
    assert_eq!(text.unwrap(), "yours");
}

#[test]
fn an_undo_never_waits_for_an_arm() {
    let course = Course::new(&format!("{WRITES}{LONG_TURN}"));
    let folder = course.folder.path();
    let arms = course.open_as_the_app();
    let arm = start_and_end_the_turn(&arms);
    arms.app.prompt_arm(&arm, "Go on").unwrap();
    hears_reading(&arms, &arm);
    let busy = rpc_error(arms.app.undo_in_folder(&undo(folder, &arms)));
    assert_eq!(busy.code, code::ARM_BUSY);
    assert!(busy.message.starts_with(&arm.0), "{}", busy.message);
    arms.app.cancel_arm(&arm).unwrap();
    let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    assert!(folder.join("notes.txt").exists());
    arms.app.undo_in_folder(&undo(folder, &arms)).unwrap();
    assert!(!folder.join("notes.txt").exists());
}

#[test]
fn an_arm_of_another_session_stops_an_undo_too() {
    let course = Course::new(WRITES);
    let folder = course.folder.path();
    let arms = course.open_as_the_app();
    start_and_end_the_turn(&arms);
    course
        .agent
        .write_script(&format!("{LOADS}{NEW}{LONG_TURN}"));
    let mut other = arms.params(None, "fake", "Explain leaves");
    other.session = open_another_session(&arms, folder);
    let second = arms.app.start_arm(&other).unwrap().arm;
    hears_reading(&arms, &second);
    let busy = rpc_error(arms.app.undo_in_folder(&undo(folder, &arms)));
    assert_eq!(busy.code, code::ARM_BUSY);
    assert!(folder.join("notes.txt").exists());
}

#[test]
fn an_arm_open_in_its_cli_stops_an_undo() {
    let course = Course::with_profile(
        &format!("{LOADS}{NEW}{WRITES}    - expect: session/close\n"),
        "attach: /bin/echo {session}\n",
    );
    let folder = course.folder.path();
    let arms = course.open_as_the_app();
    let arm = start_and_end_the_turn(&arms);
    let cli = arms.takod.connect_as(ClientKind::Cli);
    cli.attach_arm(&arm).unwrap();
    let busy = rpc_error(arms.app.undo_in_folder(&undo(folder, &arms)));
    assert_eq!(busy.code, code::ARM_BUSY);
    assert!(folder.join("notes.txt").exists());
}

#[test]
fn a_folder_the_arm_turned_into_a_link_comes_back() {
    let course = Course::new(WRITES);
    let folder = course.folder.path();
    let outside = tempfile::tempdir().unwrap();
    fs::write(outside.path().join("tree.txt"), "outside").unwrap();
    let before = course.files();
    let arms = course.open_as_the_app();
    start_and_end_the_turn(&arms);
    fs::remove_dir_all(folder.join("week-2")).unwrap();
    symlink(outside.path(), folder.join("week-2")).unwrap();
    let question = asked(arms.app.undo_in_folder(&undo(folder, &arms)));
    assert_eq!(question.files, ["week-2", "week-2/tree.txt"]);
    let lose = FolderUndoParams {
        lose_yours: question.revision,
        ..undo(folder, &arms)
    };
    arms.app.undo_in_folder(&lose).unwrap();
    assert_eq!(course.files(), before);
    let kept = fs::read_to_string(outside.path().join("tree.txt"));
    assert_eq!(kept.unwrap(), "outside");
}

#[test]
fn a_failed_save_undoes_nothing_and_a_failed_file_is_named() {
    let course = Course::new(CHANGES_THREE);
    let folder = course.folder.path();
    let arms = course.open_as_the_app();
    let store = course.wait_for_the_first_copy(&arms);
    start_and_end_the_turn(&arms);
    let after_the_arm = course.files();
    fs::write(folder.join("yours.txt"), "new").unwrap();
    set_mode(&store.join("objects"), 0o555);
    let failed = rpc_error(arms.app.undo_in_folder(&undo(folder, &arms)));
    set_mode(&store.join("objects"), 0o755);
    assert_eq!(failed.code, code::CANT_SAVE_A_COPY);
    fs::remove_file(folder.join("yours.txt")).unwrap();
    assert_eq!(course.files(), after_the_arm);

    set_mode(&folder.join("week-2"), 0o555);
    let half = arms.app.undo_in_folder(&undo(folder, &arms)).unwrap();
    set_mode(&folder.join("week-2"), 0o755);
    let not_put_back = NotPutBack {
        path: "week-2/tree.txt".to_string(),
        why: WhyNotPutBack::Failed {
            message: "Permission denied".to_string(),
        },
    };
    assert_eq!(half.not_put_back, [not_put_back]);
    let rest = arms.app.undo_in_folder(&undo(folder, &arms)).unwrap();
    assert_eq!(rest.files, ["week-2/tree.txt"]);
    redo(folder, &arms).unwrap();
    assert_eq!(course.files(), after_the_arm);
}

#[test]
fn undo_works_after_takod_starts_again() {
    let course = Course::new(CHANGES_THREE);
    let folder = course.folder.path();
    let before = course.files();
    let arms = course.open_as_the_app();
    start_and_end_the_turn(&arms);
    let after_the_arm = course.files();
    drop(arms);
    let arms = course.open_as_the_app();
    arms.app.undo_in_folder(&undo(folder, &arms)).unwrap();
    assert_eq!(course.files(), before);
    drop(arms);
    let arms = course.open_as_the_app();
    assert!(Viewer::of(&arms, &arms.session).look_at(folder).can_redo);
    redo(folder, &arms).unwrap();
    assert_eq!(course.files(), after_the_arm);
}

#[test]
fn only_the_app_can_undo_and_only_where_an_arm_wrote() {
    let course = Course::new(WRITES);
    let folder = course.folder.path();
    let arms = course.open();
    start_and_end_the_turn(&arms);
    let refused = rpc_error(arms.app.undo_in_folder(&undo(folder, &arms)));
    assert_eq!(refused.code, code::ONLY_THE_APP);
    assert!(folder.join("notes.txt").exists());

    let course = Course::new(TURN);
    let arms = course.open_as_the_app();
    let inside = course.folder.path().join("week-2");
    for folder in [course.folder.path(), &inside, Path::new("/")] {
        let unknown = rpc_error(arms.app.undo_in_folder(&undo(folder, &arms)));
        assert_eq!(unknown.code, code::NOT_FOUND);
    }
}
