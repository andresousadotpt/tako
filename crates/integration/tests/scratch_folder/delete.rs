use tako_protocol::session::{
    ConfirmedWorktree, ScratchFiles, SessionDeleteParams, UncommittedChangesData,
};

use super::*;

fn delete(seen: Option<&ScratchFiles>, session: &SessionId) -> SessionDeleteParams {
    let confirmed = seen.map(|seen| ConfirmedWorktree {
        worktree: seen.folder.clone(),
        revision: seen.revision,
    });
    SessionDeleteParams {
        session: session.clone(),
        discard: confirmed.into_iter().collect(),
        delete_anyway: Vec::new(),
        end_terminals: Vec::new(),
    }
}

fn scratch_folders(agent: &OneAgent) -> usize {
    let every_scratch_folder = agent.home.path().join("scratch");
    fs::read_dir(every_scratch_folder).unwrap().count()
}

#[test]
fn an_empty_scratch_folder_goes_at_once() {
    let agent = agent(TURN);
    let arms = agent.open_in(&[]);
    start_and_end_the_turn(&arms);
    arms.app
        .delete_session(&delete(None, &arms.session))
        .unwrap();
    assert_eq!(scratch_folders(&agent), 0);
    assert!(arms.app.list_sessions().unwrap().sessions.is_empty());
}

#[test]
fn files_are_listed_before_they_go() {
    let agent = agent(WRITES);
    let arms = agent.open_in(&[]);
    start_and_end_the_turn(&arms);
    let folder = folder_of(&agent, &arms.session);
    let refused = arms.app.delete_session(&delete(None, &arms.session));
    let error = rpc_error(refused);
    assert_eq!(error.code, code::UNCOMMITTED_CHANGES);
    let lost: UncommittedChangesData = error.data_as().unwrap();
    let files = lost.scratch.unwrap();
    assert_eq!((&files.folder, files.more_files), (&folder, 0));
    assert_eq!(files.files, ["notes.txt"]);
    assert!(folder.join("notes.txt").is_file());
    assert_eq!(arms.app.list_sessions().unwrap().sessions.len(), 1);

    arms.app
        .delete_session(&delete(Some(&files), &arms.session))
        .unwrap();
    assert_eq!(scratch_folders(&agent), 0);
    assert!(arms.app.list_sessions().unwrap().sessions.is_empty());
}

#[test]
fn a_link_goes_and_what_it_points_to_stays() {
    let agent = agent(TURN);
    let arms = agent.open_in(&[]);
    let (folder, yours) = (
        folder_of(&agent, &arms.session),
        tempfile::tempdir().unwrap(),
    );
    fs::write(yours.path().join("yours.txt"), "yours").unwrap();
    fs::remove_dir(&folder).unwrap();
    symlink(yours.path(), &folder).unwrap();
    arms.app
        .delete_session(&delete(None, &arms.session))
        .unwrap();
    assert_eq!(scratch_folders(&agent), 0);
    assert!(yours.path().join("yours.txt").is_file());
}

#[test]
fn a_delete_that_stopped_half_way_is_settled_at_the_next_start() {
    let agent = agent(WRITES);
    let arms = agent.open_in(&[]);
    let session = arms.session.clone();
    start_and_end_the_turn(&arms);
    drop(arms);
    let folder = folder_of(&agent, &session);
    let aside = folder.with_file_name(format!(".deleting-{session}"));
    fs::rename(&folder, &aside).unwrap();
    let arms = start_again(&agent, &session);
    assert!(folder.join("notes.txt").is_file());
    drop(arms);

    fs::rename(&folder, &aside).unwrap();
    let session_file = format!("sessions/{session}.yaml");
    fs::remove_file(agent.home.path().join(session_file)).unwrap();
    let _arms = start_again(&agent, &session);
    let started = Instant::now();
    while aside.exists() {
        assert!(started.elapsed() < WAIT, "the old files stay");
        thread::sleep(Duration::from_millis(20));
    }
    assert!(!folder.exists());
}
