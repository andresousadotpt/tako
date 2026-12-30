use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
#[cfg(target_os = "macos")]
use std::time::Duration;

use serde_json::json;
#[cfg(target_os = "macos")]
use tako_platform::account::Account;
use tako_protocol::agent::PermissionMode;
use tako_protocol::arm::ArmId;
use tako_protocol::code;
use tako_protocol::session::{ConfirmedWorktree, SessionRepo};
use tako_protocol::storage::RepoId;
#[cfg(target_os = "macos")]
use tako_protocol::types::TerminalId;
use tako_protocol::worktree::GitFailedData;

use super::*;
use crate::agents::env::AgentEnv;
use crate::arms::place::Place;
use crate::config::Config;
use crate::git::test_repo::{self, TestRepo, git_in};
use crate::sessions::file::{self, ArmRecord};
use crate::tasks::add_task;
use crate::worktrees::{NewWorktree, create};

fn api() -> SessionId {
    SessionId("api".to_string())
}

fn daemon_with_a_session(home: &tempfile::TempDir) -> Arc<Daemon> {
    let sessions = home.path().join("sessions");
    fs::create_dir(&sessions).unwrap();
    let file = "session: api\nmode: ask\nfolders: [/repos/api]\n";
    fs::write(sessions.join("api.yaml"), file).unwrap();
    let daemon = Daemon::new(Config::new(home.path().to_path_buf()));
    daemon.load_sessions();
    Arc::new(daemon)
}

async fn delete_api(daemon: &Arc<Daemon>) -> Result<SessionDeleteResult, RpcError> {
    let params = json!({"session": "api", "discard": [], "delete_anyway": [], "end_terminals": []});
    delete(Arc::clone(daemon), Some(params)).await
}

#[tokio::test]
async fn a_deleted_session_leaves_no_file_and_no_task() {
    let home = tempfile::tempdir().unwrap();
    let daemon = daemon_with_a_session(&home);
    add_task(&daemon, &api(), "Add retry.").unwrap();
    add_task(&daemon, &api(), "Add a limit.").unwrap();
    assert!(home.path().join("sessions/api/task-2.yaml").is_file());
    assert_eq!(
        delete_api(&daemon).await.unwrap(),
        SessionDeleteResult::default()
    );
    assert!(daemon.task(&api()).is_none());
    assert!(daemon.list_sessions().sessions.is_empty());
    let left = fs::read_dir(home.path().join("sessions")).unwrap().count();
    assert_eq!(left, 0);
}

#[tokio::test]
async fn the_name_is_free_again_with_no_old_task() {
    let home = tempfile::tempdir().unwrap();
    let folder = home.path().join("api");
    fs::create_dir(&folder).unwrap();
    let daemon = daemon_with_a_session(&home);
    add_task(&daemon, &api(), "Add retry.").unwrap();
    delete_api(&daemon).await.unwrap();
    assert_eq!(daemon.open_session(vec![folder], None).unwrap(), api());
    assert!(daemon.task(&api()).is_none());
    let first = add_task(&daemon, &api(), "Start again.").unwrap();
    assert_eq!(daemon.task(&api()).unwrap().task, first);
    assert!(home.path().join("sessions/api/task-1.yaml").is_file());
}

#[tokio::test]
async fn a_session_that_takod_cant_delete_stays() {
    let home = tempfile::tempdir().unwrap();
    let daemon = daemon_with_a_session(&home);
    let file = home.path().join("sessions/api.yaml");
    fs::remove_file(&file).unwrap();
    fs::create_dir(&file).unwrap();
    let error = delete_api(&daemon).await.unwrap_err();
    assert_eq!(error.code, code::INTERNAL_ERROR);
    assert_eq!(daemon.list_sessions().sessions.len(), 1);
}

#[tokio::test]
async fn a_delete_waits_for_a_running_push() {
    let home = tempfile::tempdir().unwrap();
    let daemon = daemon_with_a_session(&home);
    let push = daemon.pull_requests().turn(&api()).lock_owned().await;
    let a_moment = Duration::from_millis(50);
    let early = tokio::time::timeout(a_moment, delete_api(&daemon)).await;
    assert!(early.is_err());
    assert!(daemon.session_file(&api()).is_ok());
    drop(push);
    delete_api(&daemon).await.unwrap();
    assert!(daemon.session_file(&api()).is_err());
}

#[tokio::test]
async fn a_second_delete_is_not_found() {
    let home = tempfile::tempdir().unwrap();
    let daemon = daemon_with_a_session(&home);
    delete_api(&daemon).await.unwrap();
    let error = delete_api(&daemon).await.unwrap_err();
    assert_eq!(error.code, code::NOT_FOUND);
}

struct TwoRepos {
    home: tempfile::TempDir,
    api: TestRepo,
    web: TestRepo,
    daemon: Arc<Daemon>,
}

impl TwoRepos {
    fn new() -> TwoRepos {
        TwoRepos::with(|_| {})
    }

    fn with(change: impl FnOnce(&mut Config)) -> TwoRepos {
        let home = tempfile::tempdir().unwrap();
        let (api, web) = (ignoring_repo(), ignoring_repo());
        fs::create_dir(home.path().join("sessions")).unwrap();
        let folders = vec![api.path().to_path_buf(), web.path().to_path_buf()];
        let mut session = SessionFile::new(self::api(), PermissionMode::Ask, folders);
        for (repo, name) in [(&api, "api"), (&web, "web")] {
            session.repos.push(SessionRepo {
                repo: repo_id(name),
                folder: repo.path().to_path_buf(),
            });
        }
        session.arms = vec![
            arm_in(&home, &api, "api", "writer-1"),
            arm_in(&home, &web, "web", "writer-2"),
        ];
        file::write(&home.path().join("sessions"), &session).unwrap();
        let mut config = Config::new(home.path().to_path_buf());
        change(&mut config);
        let daemon = Daemon::new(config);
        daemon.agents().set_env(AgentEnv::default());
        daemon.load_sessions();
        TwoRepos {
            home,
            api,
            web,
            daemon: Arc::new(daemon),
        }
    }

    fn worktree(&self, repo: &str, arm: &str) -> PathBuf {
        let id = repo_id(repo).0;
        self.home
            .path()
            .join(WORKTREES)
            .join(id)
            .join("api")
            .join(arm)
    }

    fn api_worktree(&self) -> PathBuf {
        self.worktree("api", "writer-1")
    }

    fn web_worktree(&self) -> PathBuf {
        self.worktree("web", "writer-2")
    }

    async fn delete(
        &self,
        discard: &[ConfirmedWorktree],
        delete_anyway: &[PathBuf],
    ) -> Result<SessionDeleteResult, RpcError> {
        let params = json!({"session": "api", "discard": discard, "delete_anyway": delete_anyway, "end_terminals": []});
        delete(Arc::clone(&self.daemon), Some(params)).await
    }

    async fn asked(
        &self,
        discard: &[ConfirmedWorktree],
        delete_anyway: &[PathBuf],
    ) -> UncommittedChangesData {
        let error = self.delete(discard, delete_anyway).await.unwrap_err();
        assert_eq!(error.code, code::UNCOMMITTED_CHANGES);
        assert!(self.api_worktree().is_dir());
        assert!(self.web_worktree().is_dir());
        self.assert_session_stays();
        error.data_as().unwrap()
    }

    fn assert_session_stays(&self) {
        assert_eq!(self.daemon.list_sessions().sessions.len(), 1);
        assert!(self.home.path().join("sessions/api.yaml").is_file());
    }

    fn assert_session_is_gone(&self) {
        assert!(!self.api_worktree().exists());
        assert!(!self.web_worktree().exists());
        assert!(self.daemon.list_sessions().sessions.is_empty());
        assert!(!self.home.path().join("sessions/api.yaml").exists());
    }

    fn move_web_away(&self) -> PathBuf {
        let away = self.home.path().join("web-moved");
        fs::rename(self.web.path(), &away).unwrap();
        away
    }

    fn put_web_back(&self, away: PathBuf) {
        fs::rename(away, self.web.path()).unwrap();
    }

    fn web_folder(&self) -> PathBuf {
        self.web.path().to_path_buf()
    }
}

fn set_mode(path: &Path, mode: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

fn repo_id(name: &str) -> RepoId {
    RepoId(format!("github.com/acme/{name}"))
}

fn ignoring_repo() -> TestRepo {
    let repo = TestRepo::new();
    repo.write(".gitignore", ".env\ncache/\n");
    repo.commit("First");
    repo
}

fn arm_in(home: &tempfile::TempDir, repo: &TestRepo, name: &str, arm: &str) -> ArmRecord {
    let arm = ArmId(arm.to_string());
    let new = NewWorktree::for_arm(home.path(), repo.path(), &repo_id(name), &api(), &arm);
    let git = test_repo::git().with_worktrees_in(home.path());
    let created = create(&git, &new).unwrap();
    ArmRecord {
        arm,
        agent: "fake".to_string(),
        agent_session: None,
        old_thread: None,
        repo: repo_id(name),
        place: Some(Place::from(created)),
        merged_at: None,
        context: None,
        knowledge: None,
        queue: Vec::new(),
        model: None,
        failure: None,
        attached: None,
        before_cli: None,
        limits: None,
        rules: None,
    }
}

fn confirm(asked: &UncommittedChangesData) -> Vec<ConfirmedWorktree> {
    asked
        .worktrees
        .iter()
        .map(|work| ConfirmedWorktree {
            worktree: work.worktree.clone(),
            revision: work.revision,
        })
        .collect()
}

#[tokio::test]
async fn one_error_lists_the_changes_and_the_gone_repo_and_one_confirm_answers_both() {
    let two = TwoRepos::new();
    fs::write(two.api_worktree().join("notes.txt"), "mine\n").unwrap();
    two.move_web_away();
    let asked = two.asked(&[], &[]).await;
    assert_eq!(asked.worktrees.len(), 1);
    assert_eq!(asked.worktrees[0].files, ["notes.txt"]);
    let gone = GoneRepo {
        repo: repo_id("web"),
        folder: two.web_folder(),
    };
    assert_eq!(asked.gone, [gone]);

    let changes = confirm(&asked);
    let only_changes = two.asked(&changes, &[]).await;
    assert_eq!(only_changes, asked);
    let only_gone = two.asked(&[], &[two.web_folder()]).await;
    assert_eq!(only_gone, asked);

    two.delete(&changes, &[two.web_folder()]).await.unwrap();
    two.assert_session_is_gone();
}

#[tokio::test]
async fn a_file_that_changes_beside_a_gone_repo_asks_about_both_again() {
    let two = TwoRepos::new();
    let notes = two.api_worktree().join("notes.txt");
    fs::write(&notes, "mine\n").unwrap();
    two.move_web_away();
    let first = two.asked(&[], &[]).await;
    fs::write(&notes, "mine, and more\n").unwrap();
    let second = two.asked(&confirm(&first), &[two.web_folder()]).await;
    assert_eq!(second.gone, first.gone);
    assert_ne!(second.worktrees[0].revision, first.worktrees[0].revision);
    let answer = confirm(&second);
    two.delete(&answer, &[two.web_folder()]).await.unwrap();
    two.assert_session_is_gone();
}

#[tokio::test]
async fn delete_anyway_doesnt_skip_a_repo_that_can_be_read() {
    let two = TwoRepos::new();
    fs::write(two.web_worktree().join("notes.txt"), "mine\n").unwrap();
    let asked = two.asked(&[], &[two.web_folder()]).await;
    assert_eq!(asked.worktrees[0].files, ["notes.txt"]);
    assert!(asked.gone.is_empty());
}

#[tokio::test]
async fn a_repo_put_back_after_the_question_is_checked_again() {
    let two = TwoRepos::new();
    fs::write(two.web_worktree().join("notes.txt"), "mine\n").unwrap();
    let away = two.move_web_away();
    let gone = two.asked(&[], &[]).await;
    assert_eq!(gone.gone.len(), 1);
    assert!(gone.worktrees.is_empty());
    two.put_web_back(away);
    let asked = two.asked(&[], &[two.web_folder()]).await;
    assert_eq!(asked.worktrees[0].files, ["notes.txt"]);
    assert!(asked.gone.is_empty());
}

#[tokio::test]
async fn a_repo_git_cant_read_is_an_error_even_with_delete_anyway() {
    let two = TwoRepos::new();
    fs::remove_dir_all(two.web.path().join(".git")).unwrap();
    let error = two.delete(&[], &[two.web_folder()]).await.unwrap_err();
    assert_eq!(error.code, code::GIT_FAILED);
    assert!(two.api_worktree().is_dir());
    assert!(two.web_worktree().is_dir());
    two.assert_session_stays();
}

#[tokio::test]
async fn an_ignored_file_that_changes_after_the_question_asks_again() {
    let two = TwoRepos::new();
    let secret = two.api_worktree().join(".env");
    fs::write(&secret, "TOKEN=first1\n").unwrap();
    fs::create_dir(two.web_worktree().join("cache")).unwrap();
    fs::write(two.web_worktree().join("cache/file"), "built\n").unwrap();
    let first = two.asked(&[], &[]).await;
    assert_eq!(first.worktrees.len(), 1);
    assert_eq!(first.worktrees[0].ignored, [".env"]);
    fs::write(&secret, "TOKEN=second\n").unwrap();
    let second = two.asked(&confirm(&first), &[]).await;
    two.delete(&confirm(&second), &[]).await.unwrap();
    two.assert_session_is_gone();
}

#[tokio::test]
async fn a_change_right_before_the_removal_stops_it() {
    let two = TwoRepos::new();
    fs::write(two.api_worktree().join("notes.txt"), "mine\n").unwrap();
    let asked = two.asked(&[], &[]).await;
    let params = SessionDeleteParams {
        session: api(),
        discard: confirm(&asked),
        delete_anyway: Vec::new(),
        end_terminals: Vec::new(),
    };
    let session = two.daemon.session_file(&api()).unwrap();
    let removals: Vec<Removal> = live::targets(&session)
        .iter()
        .map(|target| removal_of(&two.daemon, &session, target))
        .collect();
    let git = test_repo::git();
    fs::write(two.api_worktree().join("later.txt"), "mine\n").unwrap();
    let api_removed = remove_if_confirmed(&git, &removals[0], &params).unwrap();
    assert_eq!(api_removed, None);
    assert!(two.api_worktree().join("later.txt").is_file());

    two.move_web_away();
    let web_removed = remove_if_confirmed(&git, &removals[1], &params).unwrap();
    assert_eq!(web_removed, None);
    assert!(two.web_worktree().is_dir());
}

#[cfg(target_os = "macos")]
struct WithAShell {
    two: TwoRepos,
    terminal: TerminalId,
    _shell: tempfile::TempDir,
}

#[cfg(target_os = "macos")]
impl WithAShell {
    async fn that_runs(script: &str) -> WithAShell {
        let shell = tempfile::tempdir().unwrap();
        let program = shell.path().join("test-shell");
        let waits = "echo > ready\nwhile :; do sleep 0.05; done\n";
        fs::write(&program, format!("#!/bin/sh\n{script}\n{waits}")).unwrap();
        set_mode(&program, 0o700);
        let two = TwoRepos::with(|config| {
            config.account = Some(Account {
                name: "example".to_string(),
                home: shell.path().to_path_buf(),
                shell: program,
                temp_folder: None,
                ssh_agent: None,
                locale: "en_US.UTF-8".to_string(),
            });
        });
        let size = json!({"columns": 80, "rows": 24, "cell_width": 8, "cell_height": 16});
        let start = json!({"kind": "shell", "folder": two.api_worktree()});
        let open = json!({"session": "api", "size": size, "start": start});
        let terminal = terminal_methods::open(Arc::clone(&two.daemon), Some(open))
            .await
            .unwrap()
            .terminal;
        let ready = two.api_worktree().join("ready");
        while !ready.is_file() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        fs::remove_file(ready).unwrap();
        WithAShell {
            two,
            terminal,
            _shell: shell,
        }
    }

    async fn delete(
        &self,
        discard: &[ConfirmedWorktree],
        end: &[TerminalId],
    ) -> Result<SessionDeleteResult, RpcError> {
        let params = json!({"session": "api", "discard": discard, "delete_anyway": [], "end_terminals": end});
        delete(Arc::clone(&self.two.daemon), Some(params)).await
    }

    async fn asked_about_the_shell(&self, discard: &[ConfirmedWorktree]) -> bool {
        let error = self.delete(discard, &[]).await.unwrap_err();
        assert_eq!(error.code, code::TERMINALS_RUNNING);
        self.assert_nothing_is_lost();
        let asked: TerminalsRunningData = error.data_as().unwrap();
        assert_eq!(asked.terminals[0].terminal, self.terminal);
        asked.changes_committed
    }

    fn assert_nothing_is_lost(&self) {
        assert_eq!(self.two.daemon.terminals().running().len(), 1);
        assert!(self.two.api_worktree().is_dir());
        self.two.assert_session_stays();
    }
}

#[cfg(target_os = "macos")]
#[tokio::test]
async fn a_shell_and_a_change_are_both_asked_about_before_anything_is_lost() {
    let setup = WithAShell::that_runs("").await;
    assert!(setup.asked_about_the_shell(&[]).await);
    let notes = setup.two.api_worktree().join("notes.txt");
    fs::write(&notes, "mine\n").unwrap();
    assert!(!setup.asked_about_the_shell(&[]).await);

    let end = [setup.terminal.clone()];
    let error = setup.delete(&[], &end).await.unwrap_err();
    assert_eq!(error.code, code::UNCOMMITTED_CHANGES);
    setup.assert_nothing_is_lost();
    assert!(notes.is_file());

    let changes = confirm(&error.data_as().unwrap());
    assert!(!setup.asked_about_the_shell(&changes).await);
    setup.delete(&changes, &end).await.unwrap();
    setup.two.assert_session_is_gone();
    assert!(setup.two.daemon.terminals().running().is_empty());
}

#[cfg(target_os = "macos")]
#[tokio::test]
async fn a_file_a_shell_writes_as_it_ends_is_asked_about() {
    let setup = WithAShell::that_runs("trap 'echo mine > late.txt; exit' HUP").await;
    let end = [setup.terminal.clone()];
    let error = setup.delete(&[], &end).await.unwrap_err();
    assert_eq!(error.code, code::UNCOMMITTED_CHANGES);
    let asked: UncommittedChangesData = error.data_as().unwrap();
    assert_eq!(asked.worktrees[0].files, ["late.txt"]);
    let two = &setup.two;
    assert!(two.api_worktree().join("late.txt").is_file());
    two.assert_session_stays();
    assert!(two.daemon.terminals().running().is_empty());

    two.delete(&confirm(&asked), &[]).await.unwrap();
    two.assert_session_is_gone();
}

#[tokio::test]
async fn a_delete_that_fails_half_way_keeps_the_session_and_works_again() {
    let two = TwoRepos::new();
    git_in(
        &two.api_worktree(),
        &["commit", "-q", "--allow-empty", "-m", "Mine"],
    );
    let web_record = two.web.path().join(".git/worktrees/writer-2/locked");
    let cache = two.web_worktree().join("cache");
    fs::create_dir(&cache).unwrap();
    fs::write(cache.join("file"), "built\n").unwrap();
    set_mode(&cache, 0o555);
    let error = two.delete(&[], &[]).await.unwrap_err();
    assert_eq!(error.code, code::GIT_FAILED);
    let failed: GitFailedData = error.data_as().unwrap();
    assert_eq!((failed.repo, failed.command), (Some(repo_id("web")), None));
    let cant_delete = format!("Can't delete {}", cache.display());
    assert!(failed.output.starts_with(&cant_delete), "{}", failed.output);
    two.assert_session_stays();
    assert!(!two.api_worktree().exists());
    assert!(web_record.is_file());

    set_mode(&cache, 0o755);
    let deleted = match two.delete(&[], &[]).await {
        Ok(deleted) => deleted,
        Err(error) => {
            let left: UncommittedChangesData = error.data_as().unwrap();
            two.delete(&confirm(&left), &[]).await.unwrap()
        }
    };
    two.assert_session_is_gone();
    let kept = KeptBranch {
        repo: repo_id("api"),
        branch: "tako/api/writer-1".to_string(),
        commits: 1,
    };
    let listed = two.api.git(&["branch", "--list", &kept.branch]);
    assert_eq!(listed, kept.branch);
    assert_eq!(deleted.kept_branches, [kept]);
}

#[tokio::test]
async fn a_session_named_like_a_path_is_refused() {
    for name in ["", ".", "..", "../sessions", "/tmp", "a/b", "api/"] {
        assert!(
            refuse_a_name_with_a_path(&SessionId(name.to_string())).is_err(),
            "{name}"
        );
    }
    assert!(refuse_a_name_with_a_path(&api()).is_ok());
}
