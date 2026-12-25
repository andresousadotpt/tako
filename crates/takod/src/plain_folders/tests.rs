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
        among(&self.config, &[folder.to_path_buf()])[0].only_reads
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

    fn fit(&self, file: &mut SessionFile) {
        let plain = among(&self.config, &file.folders);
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
    assert!(among(&setup.config, &[repo.path().to_path_buf()]).is_empty());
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
