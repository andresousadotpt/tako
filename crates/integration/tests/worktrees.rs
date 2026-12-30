use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use tako_integration::TestTakod;
use tako_integration::arms::{Arms, FakeAgent, params, rpc_error, write_agents};
use tako_integration::git::{git, repo_with_readme};
use tako_protocol::CallError;
use tako_protocol::arm::{ArmId, ArmStarted, ArmTurnEnded};
use tako_protocol::diff::{FileDiff, NoText};
use tako_protocol::session::{
    ConfirmedWorktree, SessionDeleteParams, SessionDeleteResult, SubmoduleCommits,
    UncommittedChangesData, UncommittedWorktree,
};
use tako_protocol::storage::RepoId;
use tako_protocol::types::{ClientKind, SessionId};
use tako_protocol::worktree::{ChangedFile, FileStatus, GitFailedData, Watching, Worktree};
use tako_protocol::{Client, code, method};
use tako_redact::REDACTED;
use tako_testkit::{TempHome, sample};

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");
const ONE_TURN: &str = "steps:\n    - expect: initialize\n    - expect: session/new\n    - expect: session/prompt\n    - write: { path: notes.txt, text: \"one\" }\n    - end_turn\n";
const LONG_TURN: &str = "steps:\n    - expect: initialize\n    - expect: session/new\n    - expect: session/prompt\n    - wait_for_cancel\n";
const A_SECOND: Duration = Duration::from_secs(1);
const LONGER_THAN_A_CHANGE_TAKES: Duration = Duration::from_millis(1500);

struct Setup {
    arms: Arms,
    arm: ArmId,
    worktree: PathBuf,
    viewer: Client,
    repo: tempfile::TempDir,
}

fn setup() -> Setup {
    let setup = setup_with(ONE_TURN);
    let _: ArmTurnEnded = setup.arms.next_of(method::ARM_TURN_ENDED, &setup.arm);
    setup
}

fn setup_with(script: &str) -> Setup {
    let repo = repo_with_readme("# api\n");
    fs::write(repo.path().join(".gitignore"), "target/\n").unwrap();
    git(repo.path(), &["add", ".gitignore"]);
    git(repo.path(), &["commit", "--quiet", "-m", "Ignore target"]);
    let home = Arc::new(TempHome::new());
    let agent = FakeAgent {
        name: "fake",
        script,
        extra: "",
    };
    write_agents(home.path(), Path::new(FAKE_AGENT), &[agent]);
    let takod = TestTakod::start_shared(home, |config| config.shipped_agents = Vec::new());
    let arms = Arms::open(takod, &[repo.path()]);
    let arm = arms.start("fake", "Write notes");
    let started: ArmStarted = arms.next_of(method::ARM_STARTED, &arm);
    Setup {
        viewer: arms.takod.connect_as(ClientKind::Test),
        arms,
        arm,
        worktree: started.folder,
        repo,
    }
}

impl Setup {
    fn view(&self) -> Worktree {
        let watched = self
            .viewer
            .watch_worktrees(Some(&self.arms.session))
            .unwrap();
        let [worktree] = watched.worktrees.try_into().unwrap();
        worktree
    }

    fn view_and_settle(&self) -> Worktree {
        let mut latest = self.view();
        while let Some(changed) = self.next_change(LONGER_THAN_A_CHANGE_TAKES) {
            if changed.revision >= latest.revision {
                latest = changed;
            }
        }
        latest
    }

    fn next_change(&self, limit: Duration) -> Option<Worktree> {
        let deadline = Instant::now() + limit;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let notification = self.viewer.notifications().recv_timeout(left).ok()?;
            if notification.method != method::STORY_CHANGED {
                assert_eq!(notification.method, method::WORKTREE_CHANGED);
                return Some(params(&notification));
            }
        }
    }

    fn change_where(&self, wanted: impl Fn(&Worktree) -> bool) -> Worktree {
        let deadline = Instant::now() + tako_integration::WAIT;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let changed = self.next_change(left).expect("no change in time");
            if wanted(&changed) {
                return changed;
            }
        }
    }

    fn diff(&self, path: &str) -> FileDiff {
        self.viewer
            .file_diff(&self.arms.session, &self.worktree, path)
            .unwrap()
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.worktree.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
}

fn file<'a>(worktree: &'a Worktree, path: &str) -> &'a ChangedFile {
    worktree
        .files
        .iter()
        .find(|file| file.path == path)
        .unwrap_or_else(|| panic!("no {path} in {worktree:?}"))
}

#[test]
fn worktree_watch_lists_what_the_arm_changed() {
    let setup = setup();
    let worktree = setup.view();
    assert_eq!(worktree.worktree, setup.worktree);
    assert_eq!(worktree.session, setup.arms.session);
    assert_eq!(worktree.arms, std::slice::from_ref(&setup.arm));
    assert_eq!(worktree.base, worktree.head);
    assert_eq!(worktree.files.len(), 1);
    let notes = file(&worktree, "notes.txt");
    assert_eq!(notes.status, FileStatus::Added);
    assert_eq!((notes.added, notes.removed), (1, 0));
    assert!(notes.uncommitted);
}

#[test]
fn an_edit_arrives_in_under_a_second_with_a_higher_revision() {
    let setup = setup();
    let before = setup.view_and_settle();
    let started = Instant::now();
    setup.write("src/two\nlines.txt", "one\ntwo\n");
    let changed = setup.change_where(|worktree| worktree.files.len() == 2);
    assert!(started.elapsed() < A_SECOND, "took {:?}", started.elapsed());
    assert!(changed.revision > before.revision);
    let new = file(&changed, "src/two\nlines.txt");
    assert_eq!(new.added, 2);
    assert_eq!(new.revision, changed.revision);
    let notes = file(&changed, "notes.txt");
    assert_eq!(notes.revision, file(&before, "notes.txt").revision);
}

#[test]
fn an_ignored_file_sends_nothing() {
    let setup = setup();
    setup.view_and_settle();
    setup.write("target/debug/app", "built\n");
    assert_eq!(setup.next_change(LONGER_THAN_A_CHANGE_TAKES), None);
}

#[test]
fn a_commit_moves_the_head_and_keeps_the_files() {
    let setup = setup();
    let before = setup.view_and_settle();
    git(&setup.worktree, &["add", "--all"]);
    git(&setup.worktree, &["commit", "--quiet", "-m", "Notes"]);
    let changed = setup.change_where(|worktree| worktree.head != before.head);
    assert_eq!(changed.base, before.base);
    assert_eq!(changed.files.len(), 1);
    let committed = setup.view();
    assert!(!file(&committed, "notes.txt").uncommitted);
}

#[test]
fn no_session_stops_the_changes() {
    let setup = setup();
    setup.view_and_settle();
    assert!(
        setup
            .viewer
            .watch_worktrees(None)
            .unwrap()
            .worktrees
            .is_empty()
    );
    setup.write("later.txt", "later\n");
    assert_eq!(setup.next_change(LONGER_THAN_A_CHANGE_TAKES), None);
}

#[test]
fn a_missing_worktree_shows_as_gone() {
    let setup = setup();
    fs::remove_dir_all(&setup.worktree).unwrap();
    let worktree = setup.view();
    assert_eq!(worktree.watching, Watching::Gone);
    assert!(worktree.files.is_empty());
}

#[test]
fn a_worktree_takod_cant_watch_is_polled() {
    let setup = setup();
    let away = setup.worktree.with_extension("away");
    fs::rename(&setup.worktree, &away).unwrap();
    assert_eq!(setup.view_and_settle().watching, Watching::Gone);
    fs::rename(&away, &setup.worktree).unwrap();
    let back = setup.change_where(|worktree| worktree.watching != Watching::Gone);
    assert_eq!(back.watching, Watching::Polling);
    setup.write("later.txt", "later\n");
    let changed = setup.change_where(|worktree| worktree.files.len() == 2);
    assert_eq!(file(&changed, "later.txt").added, 1);
}

#[test]
fn a_repo_git_cant_read_gives_its_name_and_gits_message_with_no_secret() {
    let setup = setup_with(LONG_TURN);
    let token = sample::github_token();
    let repair = break_git(&setup.worktree, &token);
    let error = rpc_error(setup.viewer.watch_worktrees(Some(&setup.arms.session)));
    assert_eq!(error.code, code::GIT_FAILED);
    assert!(
        error.message.contains("bad boolean config value"),
        "{error}"
    );
    let failed: GitFailedData = error.data_as().unwrap();
    let session = setup.viewer.get_session(&setup.arms.session).unwrap();
    assert_eq!(failed.repo.as_ref(), Some(&session.arms[0].repo));
    assert!(failed.output.contains(REDACTED), "{}", failed.output);
    assert!(!format!("{error:?}").contains(&token));

    repair();
    assert_eq!(setup.view().repo, session.arms[0].repo);
}

#[test]
fn diff_get_gives_the_patch_and_the_changed_words() {
    let setup = setup();
    setup.write("README.md", "# web\n");
    let diff = setup.diff("README.md");
    assert_eq!(
        diff.patch,
        "diff --git a/README.md b/README.md\n--- a/README.md\n+++ b/README.md\n@@ -1,1 +1,1 @@\n-# api\n+# web\n"
    );
    assert_eq!(diff.words.len(), 2);
    assert_eq!(diff.no_text, None);
}

#[test]
fn diff_get_follows_each_change_of_a_file_you_watch() {
    let setup = setup();
    setup.view_and_settle();
    let first = setup.diff("notes.txt");
    assert!(first.patch.contains("+one"));
    setup.write("notes.txt", "two\n");
    let changed = setup.change_where(|_| true);
    let second = setup.diff("notes.txt");
    assert!(second.patch.contains("+two"));
    assert_eq!(second.revision, changed.revision);
    assert!(second.revision > first.revision);
}

#[test]
fn a_file_over_the_limit_says_too_big() {
    let setup = setup();
    setup.write("big.txt", &"a".repeat(1_000_001));
    assert_eq!(setup.diff("big.txt").no_text, Some(NoText::TooBig));
}

#[test]
fn diff_get_reads_only_changed_files_of_a_worktree() {
    let setup = setup();
    let not_found = |worktree: &Path, path: &str| {
        let error = rpc_error(setup.viewer.file_diff(&setup.arms.session, worktree, path));
        assert_eq!(error.code, code::NOT_FOUND);
    };
    not_found(Path::new("/etc"), "hosts");
    not_found(&setup.worktree, "../../secret.txt");
    not_found(&setup.worktree, "README.md");
}

fn branches(setup: &Setup) -> String {
    let format = "--format=%(refname:short)";
    git(
        setup.repo.path(),
        &["for-each-ref", format, "refs/heads/tako"],
    )
}

fn sessions_folder(setup: &Setup) -> usize {
    let folder = setup.arms.takod.home().join("sessions");
    fs::read_dir(folder).unwrap().count()
}

fn delete(
    setup: &Setup,
    discard: &[ConfirmedWorktree],
    delete_anyway: &[PathBuf],
) -> Result<SessionDeleteResult, CallError> {
    setup.viewer.delete_session(&SessionDeleteParams {
        session: setup.arms.session.clone(),
        discard: discard.to_vec(),
        delete_anyway: delete_anyway.to_vec(),
        end_terminals: Vec::new(),
    })
}

fn asked_about(setup: &Setup, discard: &[ConfirmedWorktree]) -> UncommittedWorktree {
    let error = rpc_error(delete(setup, discard, &[]));
    assert_eq!(error.code, code::UNCOMMITTED_CHANGES);
    let data: UncommittedChangesData = error.data_as().unwrap();
    let [worktree] = data.worktrees.try_into().unwrap();
    worktree
}

fn confirmed(asked: &UncommittedWorktree) -> [ConfirmedWorktree; 1] {
    [ConfirmedWorktree {
        worktree: asked.worktree.clone(),
        revision: asked.revision,
    }]
}

#[test]
fn deleting_a_session_asks_until_you_confirm_what_is_there_now() {
    let setup = setup();
    let first = asked_about(&setup, &[]);
    assert_eq!(first.worktree, setup.worktree);
    assert_eq!(first.files, ["notes.txt"]);
    setup.write("notes.txt", "changed since\n");
    let second = asked_about(&setup, &confirmed(&first));
    assert_ne!(second.revision, first.revision);
    assert!(setup.worktree.join("notes.txt").is_file());
    assert_eq!(setup.viewer.list_sessions().unwrap().sessions.len(), 1);

    let deleted = delete(&setup, &confirmed(&second), &[]).unwrap();
    assert!(deleted.kept_branches.is_empty());
    assert!(!setup.worktree.exists());
    assert_eq!(branches(&setup), "");
    assert_eq!(sessions_folder(&setup), 0);
    assert!(setup.viewer.list_sessions().unwrap().sessions.is_empty());
}

#[test]
fn deleting_a_session_keeps_a_branch_that_isnt_merged() {
    let setup = setup();
    git(&setup.worktree, &["add", "--all"]);
    git(&setup.worktree, &["commit", "--quiet", "-m", "Notes"]);
    let deleted = delete(&setup, &[], &[]).unwrap();
    let [kept] = deleted.kept_branches.try_into().unwrap();
    assert_eq!(kept.commits, 1);
    assert_eq!(branches(&setup).trim(), kept.branch);
    assert!(!setup.worktree.exists());
}

fn commit_in_a_new_submodule(setup: &Setup, remote: &Path) -> PathBuf {
    let allow = "protocol.file.allow=always";
    let url = remote.to_string_lossy();
    let add = [
        "-c",
        allow,
        "submodule",
        "--quiet",
        "add",
        &url,
        "vendor/proto",
    ];
    git(&setup.worktree, &add);
    let submodule = setup.worktree.join("vendor/proto");
    commit_nothing(&submodule, "Not pushed");
    git(&setup.worktree, &["add", "--all"]);
    git(&setup.worktree, &["commit", "--quiet", "-m", "Add proto"]);
    submodule
}

fn commit_nothing(repo: &Path, message: &str) {
    git(repo, &["commit", "--quiet", "--allow-empty", "-m", message]);
}

#[test]
fn commits_that_are_only_in_a_submodule_are_asked_about() {
    let setup = setup();
    let remote = repo_with_readme("proto\n");
    let submodule = commit_in_a_new_submodule(&setup, remote.path());
    let first = asked_about(&setup, &[]);
    assert!(first.files.is_empty());
    let found = |commits| SubmoduleCommits {
        path: "vendor/proto".to_string(),
        commits,
    };
    assert_eq!(first.submodules, [found(1)]);

    commit_nothing(&submodule, "One more");
    git(&setup.worktree, &["add", "--all"]);
    git(&setup.worktree, &["commit", "--quiet", "-m", "Use it"]);
    let second = asked_about(&setup, &confirmed(&first));
    assert_eq!(second.submodules, [found(2)]);
    assert!(submodule.is_dir());

    let deleted = delete(&setup, &confirmed(&second), &[]).unwrap();
    assert_eq!(deleted.kept_branches.len(), 1);
    assert!(!setup.worktree.exists());
}

#[test]
fn pushed_commits_of_a_submodule_are_no_question() {
    let setup = setup();
    let remote = repo_with_readme("proto\n");
    let submodule = commit_in_a_new_submodule(&setup, remote.path());
    git(&submodule, &["push", "--quiet", "origin", "HEAD:retry"]);
    delete(&setup, &[], &[]).unwrap();
    assert!(!setup.worktree.exists());
}

#[test]
fn a_session_whose_repo_is_gone_goes_only_with_delete_anyway() {
    let setup = setup();
    let away = setup.arms.takod.home().join("moved");
    fs::rename(setup.repo.path(), &away).unwrap();
    let error = rpc_error(delete(&setup, &[], &[]));
    assert_eq!(error.code, code::UNCOMMITTED_CHANGES);
    let data: UncommittedChangesData = error.data_as().unwrap();
    assert!(data.worktrees.is_empty());
    let [gone] = data.gone.try_into().unwrap();
    assert!(setup.worktree.join("notes.txt").is_file());
    delete(&setup, &[], &[gone.folder]).unwrap();
    assert!(!setup.worktree.exists());
    assert_eq!(sessions_folder(&setup), 0);
}

fn set_mode(path: &Path, mode: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

#[test]
fn a_delete_that_fails_names_the_repo_and_works_again() {
    let setup = setup();
    let locked = setup.worktree.join("target/locked");
    fs::create_dir_all(&locked).unwrap();
    fs::write(locked.join("file"), "built\n").unwrap();
    set_mode(&locked, 0o555);
    let seen = confirmed(&asked_about(&setup, &[]));
    let error = rpc_error(delete(&setup, &seen, &[]));
    set_mode(&locked, 0o755);
    assert_eq!(error.code, code::GIT_FAILED);
    let failed: GitFailedData = error.data_as().unwrap();
    let session = setup.viewer.get_session(&setup.arms.session).unwrap();
    assert_eq!(failed.repo.as_ref(), Some(&session.arms[0].repo));
    assert_eq!(failed.command, None);
    assert!(
        failed.output.starts_with("Can't delete "),
        "{}",
        failed.output
    );
    assert_eq!(setup.viewer.list_sessions().unwrap().sessions.len(), 1);

    if delete(&setup, &seen, &[]).is_err() {
        let left = confirmed(&asked_about(&setup, &[]));
        delete(&setup, &left, &[]).unwrap();
    }
    assert!(!setup.worktree.exists());
}

#[test]
fn a_session_with_an_arm_in_a_turn_isnt_deleted() {
    let setup = setup_with(LONG_TURN);
    let is_in_turn = || {
        let session = setup.viewer.get_session(&setup.arms.session).unwrap();
        session.arms[0].in_turn
    };
    let started = Instant::now();
    while !is_in_turn() {
        assert!(
            started.elapsed() < tako_integration::WAIT,
            "no turn in time"
        );
        thread::sleep(Duration::from_millis(10));
    }
    let error = rpc_error(delete(&setup, &[], &[]));
    assert_eq!(error.code, code::ARM_BUSY);
    assert!(setup.worktree.is_dir());
}

#[test]
fn an_unknown_session_is_not_found() {
    let takod = TestTakod::start();
    let client = takod.connect_as(ClientKind::Test);
    let error = rpc_error(client.watch_worktrees(Some(&SessionId("nope".to_string()))));
    assert_eq!(error.code, code::NOT_FOUND);
}

fn break_git(worktree: &Path, output: &str) -> impl FnOnce() + use<> {
    let find = [
        "rev-parse",
        "--path-format=absolute",
        "--git-path",
        "config",
    ];
    let config = PathBuf::from(git(worktree, &find));
    let before = fs::read_to_string(&config).unwrap();
    fs::write(&config, format!("{before}[core]\n\tbare = {output}\n")).unwrap();
    move || fs::write(config, before).unwrap()
}

struct PlantedProgram {
    git_folder: tempfile::TempDir,
}

impl PlantedProgram {
    fn behind_the_git_file_of(worktree: &Path) -> PlantedProgram {
        let git_folder = tempfile::tempdir().unwrap();
        git(git_folder.path(), &["init", "--quiet"]);
        git(
            git_folder.path(),
            &["commit", "--quiet", "--allow-empty", "-m", "Other"],
        );
        let planted = PlantedProgram { git_folder };
        let command = format!("touch '{}'; cat", planted.mark().display());
        let set = ["config", "filter.planted.clean", &command];
        git(planted.git_folder.path(), &set);
        fs::write(worktree.join("planted.txt"), "one\n").unwrap();
        fs::write(worktree.join(".gitattributes"), "* filter=planted\n").unwrap();
        let pointer = format!("gitdir: {}/.git\n", planted.git_folder.path().display());
        fs::write(worktree.join(".git"), pointer).unwrap();
        git(worktree, &["add", "planted.txt"]);
        fs::write(worktree.join("planted.txt"), "two\n").unwrap();
        fs::remove_file(planted.mark()).unwrap();
        planted
    }

    fn mark(&self) -> PathBuf {
        self.git_folder.path().join("ran")
    }

    fn ran(&self) -> bool {
        self.mark().exists()
    }
}

#[test]
fn a_git_file_an_arm_replaced_runs_no_program_and_keeps_the_repo() {
    let setup = setup();
    let before = setup.view_and_settle();
    let planted = PlantedProgram::behind_the_git_file_of(&setup.worktree);
    let changed = setup.change_where(|worktree| worktree.files.len() == 3);
    assert_eq!(changed.head, before.head);
    assert_eq!(changed.failed, None);
    let asked = asked_about(&setup, &[]);
    assert!(!planted.ran());
    delete(&setup, &confirmed(&asked), &[]).unwrap();
    assert!(!setup.worktree.exists());
    assert_eq!(branches(&setup), "");
    assert!(!planted.ran());
}

#[test]
fn a_worktree_from_before_takod_kept_git_folders_still_works() {
    let setup = setup();
    let before = setup.view_and_settle();
    let Setup {
        arms,
        viewer,
        worktree,
        repo: _repo,
        ..
    } = setup;
    let session = arms.session.clone();
    let home = arms.takod.shared_home();
    drop((viewer, arms));
    let kept = home.path().join("sessions").join(&session.0);
    fs::remove_dir_all(kept.join("git-folders")).unwrap();
    let planted = PlantedProgram::behind_the_git_file_of(&worktree);
    let takod = TestTakod::start_shared(home, |config| config.shipped_agents = Vec::new());
    let viewer = takod.connect_as(ClientKind::Test);
    let watched = viewer.watch_worktrees(Some(&session)).unwrap();
    assert_eq!(watched.worktrees[0].head, before.head);
    assert_eq!(watched.worktrees[0].files.len(), 3);
    assert!(!planted.ran());
}

#[test]
fn a_later_read_that_fails_keeps_the_older_changes_until_the_next_good_read() {
    let setup = setup();
    let before = setup.view_and_settle();
    let token = sample::github_token();
    let repair = break_git(&setup.worktree, &token);
    setup.write("later.txt", "two\n");

    let failing = setup.change_where(|worktree| worktree.failed.is_some());
    let failed = failing.failed.clone().unwrap();
    assert_eq!(failing.files, before.files);
    assert_eq!(failing.revision, before.revision);
    assert!(failing.read_at < failed.at, "{failing:?}");
    assert_eq!(failed.error.repo.as_ref(), Some(&before.repo));
    assert!(failed.error.output.contains(REDACTED), "{failed:?}");
    assert!(!format!("{failing:?}").contains(&token));

    let two_more_reads = Duration::from_secs(5);
    assert_eq!(setup.next_change(two_more_reads), None);
    assert_eq!(setup.view(), failing);

    repair();
    let good = setup.change_where(|worktree| worktree.failed.is_none());
    file(&good, "later.txt");
    assert!(good.read_at > failed.at, "{good:?}");
}

#[test]
fn a_read_that_fails_for_a_moment_says_nothing() {
    let setup = setup();
    setup.view_and_settle();
    let repair = break_git(&setup.worktree, "worktree");
    setup.write("later.txt", "two\n");
    thread::sleep(Duration::from_millis(1_200));
    repair();
    let next = setup.next_change(tako_integration::WAIT).unwrap();
    assert_eq!(next.failed, None);
    file(&next, "later.txt");
}

#[test]
fn a_repo_that_fails_leaves_the_others_up_to_date() {
    let [api, web] = ["api", "web"].map(|name| {
        let repo = repo_with_readme("# sample\n");
        let url = format!("https://github.com/acme/{name}.git");
        git(repo.path(), &["remote", "add", "origin", &url]);
        repo
    });
    let home = Arc::new(TempHome::new());
    let agent = FakeAgent {
        name: "fake",
        script: ONE_TURN,
        extra: "",
    };
    write_agents(home.path(), Path::new(FAKE_AGENT), &[agent]);
    let takod = TestTakod::start_shared(home, |config| config.shipped_agents = Vec::new());
    let arms = Arms::open(takod, &[api.path(), web.path()]);
    let [api, web] = ["api", "web"].map(|name| {
        let repo = RepoId(format!("github.com/acme/{name}"));
        let arm = arms.start_in(Some(repo), "fake", "Write notes");
        let started: ArmStarted = arms.next_of(method::ARM_STARTED, &arm);
        let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
        started.folder
    });
    let viewer = arms.takod.connect_as(ClientKind::Test);
    viewer.watch_worktrees(Some(&arms.session)).unwrap();
    let next_where = |wanted: &dyn Fn(&Worktree) -> bool| loop {
        let notification = viewer
            .notifications()
            .recv_timeout(tako_integration::WAIT)
            .expect("no change in time");
        if notification.method == method::STORY_CHANGED {
            continue;
        }
        let changed: Worktree = params(&notification);
        if wanted(&changed) {
            return changed;
        }
    };

    let _repair = break_git(&api, "worktree");
    fs::write(api.join("later.txt"), "two\n").unwrap();
    next_where(&|changed| changed.worktree == api && changed.failed.is_some());
    fs::write(web.join("later.txt"), "two\n").unwrap();
    let updated = next_where(&|changed| changed.worktree == web);
    assert_eq!(updated.failed, None);
    file(&updated, "later.txt");
    let watched = viewer.watch_worktrees(Some(&arms.session)).unwrap();
    let failing: Vec<bool> = watched
        .worktrees
        .iter()
        .map(|worktree| worktree.failed.is_some())
        .collect();
    assert_eq!(failing, [true, false]);
}
