use std::path::PathBuf;

use serde_json::Value;
use tako_integration::arms::params;
use tako_protocol::arm::{ArmUpdate, FOLDER_ADDED, FolderAddedUpdate};

use super::*;

fn added(updates: &[Value]) -> Vec<PathBuf> {
    let updates = updates.iter().filter_map(FolderAddedUpdate::of);
    updates.map(|added| added.folder).collect()
}

fn thread_of(arms: &Arms, arm: &ArmId) -> Vec<Value> {
    arms.app.arm_history(arm).unwrap().updates
}

#[test]
fn the_thread_says_that_your_first_folder_is_in_the_session() {
    let agent = agent(TURN);
    let arms = agent.open_in(&[]);
    let arm = start_and_end_the_turn(&arms);
    assert!(added(&thread_of(&arms, &arm)).is_empty());

    let first = agent.repo.path().to_path_buf();
    arms.app.add_folder(&arms.session, first.clone()).unwrap();
    let line = arms.next_where(|sent| {
        let update = sent.params.as_ref().map(|params| &params["update"]);
        update.is_some_and(|update| update["sessionUpdate"] == FOLDER_ADDED)
    });
    let line: ArmUpdate = params(&line);
    assert_eq!(line.arm, arm);
    assert_eq!(added(&[line.update]), std::slice::from_ref(&first));

    let second = tempfile::tempdir().unwrap();
    arms.app
        .add_folder(&arms.session, second.path().to_path_buf())
        .unwrap();
    assert_eq!(added(&thread_of(&arms, &arm)), [first]);
}

#[test]
fn a_session_in_your_folder_says_nothing_about_a_second_one() {
    let agent = agent(TURN);
    let arms = agent.open_in(&[agent.repo.path()]);
    let arm = start_and_end_the_turn(&arms);
    let second = tempfile::tempdir().unwrap();
    arms.app
        .add_folder(&arms.session, second.path().to_path_buf())
        .unwrap();
    assert!(added(&thread_of(&arms, &arm)).is_empty());
}
