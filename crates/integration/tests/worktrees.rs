use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tako_integration::TestTakod;
use tako_integration::arms::{Arms, FakeAgent, params, rpc_error, write_agents};
use tako_integration::git::{git, repo_with_readme};
use tako_protocol::arm::{ArmId, ArmStarted, ArmTurnEnded};
use tako_protocol::types::{ClientKind, SessionId};
use tako_protocol::worktree::{ChangedFile, FileStatus, Watching, Worktree};
use tako_protocol::{Client, code, method};
use tako_testkit::TempHome;

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");
const ONE_TURN: &str = "steps:\n    - expect: initialize\n    - expect: session/new\n    - expect: session/prompt\n    - write: { path: notes.txt, text: \"one\" }\n    - end_turn\n";
const A_SECOND: Duration = Duration::from_secs(1);
const LONGER_THAN_A_CHANGE_TAKES: Duration = Duration::from_millis(1500);

struct Setup {
    arms: Arms,
    arm: ArmId,
    worktree: PathBuf,
    viewer: Client,
    _repo: tempfile::TempDir,
}

fn setup() -> Setup {
    let repo = repo_with_readme("# api\n");
    fs::write(repo.path().join(".gitignore"), "target/\n").unwrap();
    git(repo.path(), &["add", ".gitignore"]);
    git(repo.path(), &["commit", "--quiet", "-m", "Ignore target"]);
    let home = Arc::new(TempHome::new());
    let agent = FakeAgent {
        name: "fake",
        script: ONE_TURN,
        extra: "",
    };
    write_agents(home.path(), Path::new(FAKE_AGENT), &[agent]);
    let takod = TestTakod::start_shared(home, |config| config.shipped_agents = Vec::new());
    let arms = Arms::open(takod, &[repo.path()]);
    let arm = arms.start("fake", "Write notes");
    let started: ArmStarted = arms.next_of(method::ARM_STARTED, &arm);
    let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    Setup {
        viewer: arms.takod.connect_as(ClientKind::Test),
        arms,
        arm,
        worktree: started.worktree,
        _repo: repo,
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
            latest = changed;
        }
        latest
    }

    fn next_change(&self, limit: Duration) -> Option<Worktree> {
        let notification = self.viewer.notifications().recv_timeout(limit).ok()?;
        assert_eq!(notification.method, method::WORKTREE_CHANGED);
        Some(params(&notification))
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
fn a_repo_git_cant_read_gives_gits_message() {
    let setup = setup();
    fs::write(setup.worktree.join(".git"), "gitdir: /no/such/folder\n").unwrap();
    let error = rpc_error(setup.viewer.watch_worktrees(Some(&setup.arms.session)));
    assert_eq!(error.code, code::GIT_FAILED);
    assert!(error.message.contains("not a git repository"), "{error}");
}

#[test]
fn an_unknown_session_is_not_found() {
    let takod = TestTakod::start();
    let client = takod.connect_as(ClientKind::Test);
    let error = rpc_error(client.watch_worktrees(Some(&SessionId("nope".to_string()))));
    assert_eq!(error.code, code::NOT_FOUND);
}
