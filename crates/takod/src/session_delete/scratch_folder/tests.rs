use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::json;
use tako_protocol::code;
use tako_protocol::session::{ConfirmedWorktree, SessionDeleteResult, UncommittedChangesData};
use tako_protocol::trust::TrustState;
use tako_protocol::types::SessionId;

use super::super::{delete, is_all_committed};
use super::*;
use crate::agents::env::AgentEnv;
use crate::config::Config;
use crate::git::test_repo::TestRepo;
use crate::trust::Known;

struct Setup {
    home: tempfile::TempDir,
    daemon: Arc<Daemon>,
    session: SessionId,
}

impl Setup {
    fn new() -> Setup {
        let home = tempfile::tempdir().unwrap();
        fs::create_dir(home.path().join("sessions")).unwrap();
        let daemon = Arc::new(Daemon::new(Config::new(home.path().to_path_buf())));
        daemon.agents().set_env(AgentEnv::default());
        let session = daemon.open_session_with_no_folder(None).unwrap();
        Setup {
            home,
            daemon,
            session,
        }
    }

    fn folder(&self) -> PathBuf {
        scratch::folder_of(self.home.path(), &self.session)
    }

    fn write(&self, file: &str, text: &str) {
        fs::write(self.folder().join(file), text).unwrap();
    }

    async fn delete(&self, seen: Option<&ScratchFiles>) -> Result<SessionDeleteResult, RpcError> {
        let discard: Vec<ConfirmedWorktree> = seen.map(confirmed).into_iter().collect();
        let params = json!({"session": self.session, "discard": discard, "delete_anyway": [], "end_terminals": []});
        delete(Arc::clone(&self.daemon), Some(params)).await
    }

    async fn asked(&self, seen: Option<&ScratchFiles>) -> ScratchFiles {
        let error = self.delete(seen).await.unwrap_err();
        assert_eq!(error.code, code::UNCOMMITTED_CHANGES);
        self.assert_session_stays();
        let lost: UncommittedChangesData = error.data_as().unwrap();
        assert!(!is_all_committed(&lost));
        lost.scratch.unwrap()
    }

    fn session_file(&self) -> PathBuf {
        let name = format!("{}.yaml", self.session);
        self.home.path().join("sessions").join(name)
    }

    fn assert_session_stays(&self) {
        assert_eq!(self.daemon.list_sessions().sessions.len(), 1);
        assert!(self.folder().is_dir());
    }

    fn assert_everything_is_gone(&self) {
        assert!(self.daemon.list_sessions().sessions.is_empty());
        assert!(!self.session_file().exists());
        let every_scratch_folder = self.home.path().join(scratch::SCRATCH);
        assert_eq!(fs::read_dir(every_scratch_folder).unwrap().count(), 0);
    }
}

fn confirmed(seen: &ScratchFiles) -> ConfirmedWorktree {
    ConfirmedWorktree {
        worktree: seen.folder.clone(),
        revision: seen.revision,
    }
}

#[tokio::test]
async fn an_empty_scratch_folder_goes_and_doesnt_ask() {
    let setup = Setup::new();
    setup.delete(None).await.unwrap();
    setup.assert_everything_is_gone();
}

#[tokio::test]
async fn files_are_listed_first_and_go_only_after_you_confirm() {
    let setup = Setup::new();
    setup.write("plan.md", "plan");
    setup.write(".env", "TOKEN=example");
    let asked = setup.asked(None).await;
    assert_eq!(asked.folder, setup.folder());
    assert_eq!(asked.files, [".env", "plan.md"]);
    assert_eq!(asked.more_files, 0);
    setup.delete(Some(&asked)).await.unwrap();
    setup.assert_everything_is_gone();
}

#[tokio::test]
async fn a_file_that_changes_after_the_question_asks_again() {
    let setup = Setup::new();
    setup.write("plan.md", "plan");
    let first = setup.asked(None).await;
    setup.write("plan.md", "plan, and more");
    let second = setup.asked(Some(&first)).await;
    setup.write("later.md", "");
    let third = setup.asked(Some(&second)).await;
    assert_eq!(third.files, ["later.md", "plan.md"]);
    setup.delete(Some(&third)).await.unwrap();
    setup.assert_everything_is_gone();
}

#[tokio::test]
async fn a_file_written_right_before_the_delete_stops_it() {
    let setup = Setup::new();
    let file = setup.daemon.session_file(&setup.session).unwrap();
    let params = SessionDeleteParams {
        session: setup.session.clone(),
        discard: Vec::new(),
        delete_anyway: Vec::new(),
        end_terminals: Vec::new(),
    };
    setup.write("later.md", "mine");
    let taken = take_if_confirmed(&setup.daemon, &file, &params)
        .await
        .unwrap();
    assert!(matches!(taken, Taken::Unconfirmed));
    assert_eq!(fs::read(setup.folder().join("later.md")).unwrap(), b"mine");
}

#[tokio::test]
async fn a_failed_delete_keeps_every_file_and_works_again() {
    let setup = Setup::new();
    setup.write("plan.md", "plan");
    let asked = setup.asked(None).await;
    let session_file = setup.session_file();
    let saved = fs::read(&session_file).unwrap();
    fs::remove_file(&session_file).unwrap();
    fs::create_dir(&session_file).unwrap();
    let error = setup.delete(Some(&asked)).await.unwrap_err();
    assert_eq!(error.code, code::INTERNAL_ERROR);
    setup.assert_session_stays();
    assert_eq!(fs::read(setup.folder().join("plan.md")).unwrap(), b"plan");

    fs::remove_dir(&session_file).unwrap();
    fs::write(&session_file, saved).unwrap();
    setup.delete(Some(&asked)).await.unwrap();
    setup.assert_everything_is_gone();
}

#[tokio::test]
async fn a_link_in_place_of_the_folder_goes_and_your_files_stay() {
    let (setup, yours) = (Setup::new(), TestRepo::with_a_commit());
    yours.write("yours.txt", "yours");
    fs::remove_dir(setup.folder()).unwrap();
    symlink(yours.path(), setup.folder()).unwrap();
    setup.delete(None).await.unwrap();
    setup.assert_everything_is_gone();
    assert!(yours.path().join("yours.txt").is_file());
}

#[tokio::test]
async fn a_folder_you_added_stays() {
    let (setup, yours) = (Setup::new(), tempfile::tempdir().unwrap());
    fs::write(yours.path().join("yours.txt"), "yours").unwrap();
    let added = yours.path().to_path_buf();
    setup
        .daemon
        .change_session(&setup.session, |file| file.folders.push(added));
    setup.delete(None).await.unwrap();
    setup.assert_everything_is_gone();
    assert!(yours.path().join("yours.txt").is_file());
}

#[tokio::test]
async fn the_next_folder_with_the_same_path_isnt_trusted() {
    let setup = Setup::new();
    let known = Known {
        repo: None,
        state: TrustState::Trusted,
        digest: "3f1c".to_string(),
    };
    let folder: &Path = &setup.folder();
    setup.daemon.trust().remember(folder, known);
    setup.delete(None).await.unwrap();
    assert!(!setup.daemon.trust().is_trusted(folder));
}
