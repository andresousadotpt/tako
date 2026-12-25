use std::os::unix::fs::symlink;

use tako_protocol::code;

use super::*;
use crate::agents::env::{AgentEnv, AgentEnvSetup};
use crate::git::test_repo::TestRepo;

struct Setup {
    _root: tempfile::TempDir,
    user_home: PathBuf,
    config: Config,
}

impl Setup {
    fn new() -> Setup {
        let root = tempfile::tempdir().unwrap();
        let user_home = fs::canonicalize(root.path()).unwrap().join("example");
        for name in ["Documents/course", "Desktop", "Downloads", ".tako/sessions"] {
            fs::create_dir_all(user_home.join(name)).unwrap();
        }
        let config = Config {
            agent_env: AgentEnvSetup {
                user_home: Some(user_home.clone()),
                ..AgentEnvSetup::default()
            },
            ..Config::new(user_home.join(".tako"))
        };
        Setup {
            _root: root,
            user_home,
            config,
        }
    }

    fn why(&self, folder: &Path) -> Option<WhyOnlyReads> {
        among(&self.config, &self.session(PermissionMode::Ask, folder))[0].only_reads
    }

    fn daemon(&self) -> Arc<Daemon> {
        let daemon = Daemon::new(self.config.clone());
        daemon.agents().set_env(AgentEnv::default());
        Arc::new(daemon)
    }

    fn course(&self) -> PathBuf {
        self.user_home.join("Documents/course")
    }

    fn fitted(&self, mode: PermissionMode, folder: &Path) -> SessionFile {
        let mut file = self.session(mode, folder);
        self.fit(&mut file);
        file
    }

    fn session(&self, mode: PermissionMode, folder: &Path) -> SessionFile {
        SessionFile::new(
            SessionId("course".to_string()),
            mode,
            vec![folder.to_path_buf()],
        )
    }

    fn scratch_session(&self) -> SessionFile {
        let home = &self.config.home;
        let folder = scratch::folder_of(home, &SessionId("course".to_string()));
        let mut file = self.session(PermissionMode::AcceptEdits, &folder);
        file.has_scratch_folder = true;
        scratch::make_again_if_gone(home, &file).unwrap();
        file
    }

    fn scratch_session_with(&self, folder: &Path) -> SessionFile {
        let mut file = self.scratch_session();
        file.folders.push(folder.to_path_buf());
        file
    }

    fn fit(&self, file: &mut SessionFile) {
        let plain = among(&self.config, file);
        fit(file, &plain, PermissionMode::AcceptEdits);
    }
}

#[test]
fn the_biggest_folders_are_only_read_and_a_folder_in_them_isnt() {
    let setup = Setup::new();
    let home = &setup.user_home;
    for big in ["", "Documents", "Desktop", "Downloads"] {
        assert_eq!(setup.why(&home.join(big)), Some(WhyOnlyReads::BigFolder));
    }
    assert_eq!(setup.why(Path::new("/")), Some(WhyOnlyReads::BigFolder));
    assert_eq!(setup.why(&setup.course()), None);
}

#[test]
fn a_link_to_a_big_folder_is_only_read_too() {
    let setup = Setup::new();
    let link = setup.user_home.join("docs");
    symlink(setup.user_home.join("Documents"), &link).unwrap();
    assert_eq!(setup.why(&link), Some(WhyOnlyReads::BigFolder));
}

#[test]
fn takos_folder_and_the_folders_around_it_and_in_it_are_only_read() {
    let mut setup = Setup::new();
    let home = setup.user_home.clone();
    let holds_tako = Some(WhyOnlyReads::HoldsTako);
    assert_eq!(setup.why(&home.join(".tako")), holds_tako);
    assert_eq!(setup.why(&home.join(".tako/sessions")), holds_tako);
    setup.config.home = home.join("Documents/course/tako");
    fs::create_dir_all(&setup.config.home).unwrap();
    assert_eq!(setup.why(&setup.course()), holds_tako);
}

#[test]
fn a_repo_with_a_commit_isnt_a_plain_folder() {
    let setup = Setup::new();
    let (repo, no_commit) = (TestRepo::with_a_commit(), TestRepo::new());
    let in_a_repo = setup.session(PermissionMode::Ask, repo.path());
    assert!(among(&setup.config, &in_a_repo).is_empty());
    assert_eq!(setup.why(no_commit.path()), None);
}

#[test]
fn a_repo_with_a_remote_and_no_commit_starts_in_ask() {
    let (setup, clone) = (Setup::new(), TestRepo::new());
    clone.git(&["remote", "add", "origin", "https://example.com/acme/api"]);
    let fitted = setup.fitted(PermissionMode::AcceptEdits, clone.path());
    assert_eq!(fitted.mode, PermissionMode::Ask);
    clone.write("a.rs", "");
    clone.commit("First");
    let fitted = setup.fitted(PermissionMode::AcceptEdits, clone.path());
    assert_eq!(fitted.mode, PermissionMode::AcceptEdits);
}

#[test]
fn a_plain_folder_starts_in_ask_and_keeps_the_mode_you_picked() {
    let setup = Setup::new();
    let course = setup.course();
    let fitted = setup.fitted(PermissionMode::AcceptEdits, &course);
    assert_eq!(fitted.mode, PermissionMode::Ask);
    assert_eq!(fitted.only_reads, None);
    let mut picked = setup.session(PermissionMode::AcceptEdits, &course);
    picked.picked_mode = true;
    setup.fit(&mut picked);
    assert_eq!(picked.mode, PermissionMode::AcceptEdits);
}

#[test]
fn a_repo_keeps_your_default_mode() {
    let setup = Setup::new();
    let repo = TestRepo::with_a_commit();
    let fitted = setup.fitted(PermissionMode::AcceptEdits, repo.path());
    assert_eq!(fitted.mode, PermissionMode::AcceptEdits);
}

#[test]
fn a_big_folder_is_read_only_whatever_mode_you_picked() {
    let setup = Setup::new();
    let documents = setup.user_home.join("Documents");
    let mut file = setup.session(PermissionMode::FullAccess, &documents);
    file.picked_mode = true;
    setup.fit(&mut file);
    assert_eq!(file.mode, PermissionMode::ReadOnly);
    let only_reads = file.only_reads.clone().unwrap();
    assert_eq!(only_reads.folder, documents);
    assert_eq!(only_reads.why, WhyOnlyReads::BigFolder);
}

#[test]
fn a_folder_that_holds_too_much_stays_read_only_until_a_copy_fits() {
    let setup = Setup::new();
    let course = setup.course();
    let mut file = setup.session(PermissionMode::Ask, &course);
    file.only_read(OnlyReads {
        folder: course,
        why: WhyOnlyReads::HoldsTooMuch,
    });
    let before = file.clone();
    setup.fit(&mut file);
    assert_eq!(file, before);
}

#[tokio::test]
async fn you_cant_pick_another_mode_where_arms_only_read() {
    let setup = Setup::new();
    let documents = setup.user_home.join("Documents");
    let daemon = setup.daemon();
    let opened = daemon.open_new_session(vec![documents], None).unwrap();
    let pick = |mode: &str| {
        let params = serde_json::json!({"session": opened, "mode": mode});
        mode_methods::set_session_mode(Arc::clone(&daemon), Some(params))
    };
    let refused = pick("ask").await.unwrap_err();
    assert_eq!(refused.code, code::MODE_NOT_OFFERED);
    assert_eq!(
        refused.message,
        "Arms only read in ~/Documents itself, because it holds too much. \
         Open a folder in it to let them write."
    );
    pick("read_only").await.unwrap();
    let file = daemon.session_file(&opened).unwrap();
    assert_eq!(file.mode, PermissionMode::ReadOnly);
}

#[tokio::test]
async fn a_session_with_a_folder_that_holds_too_much_becomes_read_only() {
    let setup = Setup::new();
    let course = setup.course();
    let daemon = setup.daemon();
    let session = daemon.open_new_session(vec![course.clone()], None).unwrap();
    holds_too_much(&daemon, &session, &course);
    let file = daemon.session_file(&session).unwrap();
    assert_eq!(file.mode, PermissionMode::ReadOnly);
    save_copies(&daemon, &session).await;
    let file = daemon.session_file(&session).unwrap();
    assert_eq!((file.mode, file.only_reads), (PermissionMode::Ask, None));
}

#[test]
fn the_own_scratch_folder_starts_in_your_default() {
    let setup = Setup::new();
    let mut file = setup.scratch_session();
    setup.fit(&mut file);
    assert_eq!(
        (file.mode, file.only_reads),
        (PermissionMode::AcceptEdits, None)
    );
}

#[test]
fn a_folder_you_add_to_a_scratch_folder_moves_it_to_ask() {
    let setup = Setup::new();
    let mut file = setup.scratch_session();
    file.folders.push(setup.course());
    setup.fit(&mut file);
    assert_eq!((file.mode, file.only_reads), (PermissionMode::Ask, None));
}

#[test]
fn every_folder_around_the_own_scratch_folder_stays_read_only() {
    let setup = Setup::new();
    let own = setup.scratch_session().folders.remove(0);
    let other = SessionId("other".to_string());
    let others = scratch::make(&setup.config.home, &other).unwrap();
    fs::create_dir(own.join("inside")).unwrap();
    let every_scratch_folder = own.parent().unwrap();
    for folder in [every_scratch_folder, &others, &own.join("inside")] {
        let mut file = setup.scratch_session_with(folder);
        setup.fit(&mut file);
        let only_reads = file.only_reads.unwrap();
        assert_eq!(only_reads.folder, folder);
        assert_eq!(only_reads.why, WhyOnlyReads::HoldsTako);
    }
}

#[test]
fn a_link_in_place_of_the_own_scratch_folder_isnt_an_exception() {
    let setup = Setup::new();
    let file = setup.scratch_session();
    let own = &file.folders[0];
    fs::remove_dir(own).unwrap();
    symlink(setup.config.home.join("sessions"), own).unwrap();
    assert!(why_the_session_only_reads(&setup.config, &file, own).is_some());
}

#[tokio::test]
async fn a_scratch_folder_that_fits_again_goes_back_to_your_default() {
    let setup = Setup::new();
    let daemon = setup.daemon();
    let session = daemon.open_session_with_no_folder(None).unwrap();
    let folder = daemon.session_file(&session).unwrap().folders.remove(0);
    let mode = || daemon.session_file(&session).unwrap().mode;
    assert_eq!(mode(), PermissionMode::AcceptEdits);
    holds_too_much(&daemon, &session, &folder);
    assert_eq!(mode(), PermissionMode::ReadOnly);
    save_copies(&daemon, &session).await;
    assert_eq!(mode(), PermissionMode::AcceptEdits);
}
