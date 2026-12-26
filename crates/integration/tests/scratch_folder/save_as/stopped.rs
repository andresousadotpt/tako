use std::os::unix::fs::MetadataExt;
use std::process::Command;
use std::time::UNIX_EPOCH;

use super::*;

fn left_behind(field: &str, saving: &Saving, was_there: bool) -> String {
    let scratch = fs::metadata(&saving.scratch).unwrap();
    let made = scratch.created().unwrap().duration_since(UNIX_EPOCH);
    format!(
        "\n{field}:\n    to: {}\n    was_there: {was_there}\n    mark:\n        inode: {}\n        made_at: {}\n",
        saving.to().display(),
        scratch.ino(),
        made.unwrap().as_nanos()
    )
}

fn stop_with(saving: Saving, left_behind: &str, change: impl FnOnce(&Path, &Path)) -> Saving {
    let to = saving.to();
    let Saving {
        agent,
        arms,
        scratch,
        code,
    } = saving;
    let (session, file) = (arms.session.clone(), agent.session_file(&arms));
    drop(arms);
    let text = fs::read_to_string(&file).unwrap();
    fs::write(&file, text + left_behind).unwrap();
    change(&scratch, &to);
    Saving {
        arms: start_again_as_the_app(&agent, &session),
        agent,
        scratch,
        code,
    }
}

fn copy_all(from: &Path, to: &Path) {
    let copied = Command::new("/bin/cp")
        .args(["-Rp"])
        .args([from, to])
        .status();
    assert!(copied.unwrap().success());
}

fn is_settled(saving: &Saving) {
    wait_until("the end of a save", || {
        let saved = saving.agent.saved(&saving.arms);
        !saved.contains("saving:") && !saved.contains("saved:")
    });
}

#[test]
fn a_stop_before_the_move_leaves_all_as_it_was() {
    let saving = Saving::new(WRITES);
    let arm = start_and_end_the_turn(&saving.arms);
    let left = left_behind("saving", &saving, false);
    let saving = stop_with(saving, &left, |_, _| {});
    is_settled(&saving);
    saving.is_not_moved();
    assert!(listed_arm(&saving.arms, &arm).has_agent_session);
    assert_eq!(fs::read(saving.scratch.join("notes.txt")).unwrap(), b"one");
    assert!(!saving.to().exists());
    saving.agent.write_script(LOADS);
    saving.save().unwrap();
    saving.is_in(&saving.to());
}

#[test]
fn a_stop_in_the_middle_of_a_copy_takes_the_copy_back() {
    let saving = Saving::new(WRITES);
    start_and_end_the_turn(&saving.arms);
    let left = left_behind("saving", &saving, false);
    let saving = stop_with(saving, &left, |_, to| {
        fs::create_dir(to).unwrap();
        fs::write(to.join("notes.txt"), "o").unwrap();
    });
    is_settled(&saving);
    saving.is_not_moved();
    assert_eq!(fs::read(saving.scratch.join("notes.txt")).unwrap(), b"one");
    assert!(!saving.to().exists());
}

#[test]
fn a_stop_right_after_the_move_goes_on() {
    let saving = Saving::new(WRITES);
    let arm = start_and_end_the_turn(&saving.arms);
    let left = left_behind("saving", &saving, false);
    let saving = stop_with(saving, &left, |scratch, to| {
        fs::rename(scratch, to).unwrap();
    });
    is_settled(&saving);
    saving.is_in(&saving.to());
    assert!(!saving.scratch.exists());
    assert_eq!(info(&saving.arms).mode, PermissionMode::Ask);
    saving.agent.write_script(&format!("{LOADS}{NEW}{TURN}"));
    saving.arms.app.prompt_arm(&arm, "Go on").unwrap();
    let started: ArmStarted = saving.arms.next_of(method::ARM_STARTED, &arm);
    turn_ends(&saving.arms, &arm);
    assert_eq!(started.folder, saving.to());
    assert_eq!(fs::read(saving.to().join("notes.txt")).unwrap(), b"one");
}

#[test]
fn a_stop_after_a_copy_deletes_only_what_is_the_same() {
    let saving = Saving::new(WRITES);
    start_and_end_the_turn(&saving.arms);
    let left = left_behind("saved", &saving, false);
    saving.save().unwrap();
    let saving = stop_with(saving, &left, |scratch, to| {
        copy_all(to, scratch);
        fs::write(scratch.join("late.txt"), "late").unwrap();
    });
    wait_until("the end of the old copy", || {
        !saving.scratch.join("notes.txt").exists()
    });
    saving.is_in(&saving.to());
    assert_eq!(fs::read(saving.scratch.join("late.txt")).unwrap(), b"late");
    assert_eq!(fs::read(saving.to().join("notes.txt")).unwrap(), b"one");

    let saving = stop_with(saving, "", |scratch, _| {
        fs::remove_file(scratch.join("late.txt")).unwrap();
    });
    is_settled(&saving);
    assert!(!saving.scratch.exists());
    saving.is_in(&saving.to());
}
