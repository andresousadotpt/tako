use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use tako_integration::WAIT;
use tako_integration::arms::{Arms, params};
use tako_integration::git::git;
use tako_integration::one_agent::TURN;
use tako_protocol::arm::{ArmId, ArmTurnEnded};
use tako_protocol::types::{ClientKind, SessionId};
use tako_protocol::worktree::{ChangedFile, FileStatus, Watching, WhyLeftOut, Worktree};
use tako_protocol::{Client, method};

use super::{Course, WRITES, open_another_session, saved_store, start_and_end_the_turn};

const A_SECOND: Duration = Duration::from_secs(1);
const LONGER_THAN_A_CHANGE_TAKES: Duration = Duration::from_millis(1500);

pub struct Viewer {
    client: Client,
    session: SessionId,
}

impl Viewer {
    pub fn of(arms: &Arms, session: &SessionId) -> Viewer {
        Viewer {
            client: arms.takod.connect_as(ClientKind::Test),
            session: session.clone(),
        }
    }

    pub fn look(&self) -> Vec<Worktree> {
        let watched = self.client.watch_worktrees(Some(&self.session));
        watched.unwrap().worktrees
    }

    pub fn look_at(&self, folder: &Path) -> Worktree {
        let mut shown = self.look().into_iter();
        shown.find(|shown| shown.worktree == folder).unwrap()
    }

    fn next_change(&self, limit: Duration) -> Option<Worktree> {
        let deadline = Instant::now() + limit;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let notification = self.client.notifications().recv_timeout(left).ok()?;
            if notification.method == method::WORKTREE_CHANGED {
                return Some(params(&notification));
            }
        }
    }

    pub fn settle(&self) {
        while self.next_change(LONGER_THAN_A_CHANGE_TAKES).is_some() {}
    }

    pub fn change_where(&self, wanted: impl Fn(&Worktree) -> bool) -> Worktree {
        let deadline = Instant::now() + WAIT;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let changed = self.next_change(left).expect("no change in time");
            if wanted(&changed) {
                return changed;
            }
        }
    }

    fn patch(&self, folder: &Path, path: &str) -> String {
        let diff = self.client.file_diff(&self.session, folder, path);
        diff.unwrap().patch
    }
}

fn names(shown: &Worktree) -> Vec<&str> {
    let files: &[ChangedFile] = &shown.files;
    files.iter().map(|file| file.path.as_str()).collect()
}

fn turn_ends(arms: &Arms, arm: &ArmId) {
    let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, arm);
}

#[test]
fn it_shows_each_change_since_the_first_arm_started() {
    let course = Course::new(&format!("{WRITES}{TURN}"));
    fs::write(course.folder.path().join(".env"), "PLACEHOLDER=1\n").unwrap();
    let arms = course.open();
    let viewer = Viewer::of(&arms, &arms.session);
    assert!(viewer.look().is_empty());

    let arm = start_and_end_the_turn(&arms);
    let folder = course.folder.path();
    let shown = viewer.look_at(folder);
    assert_eq!(names(&shown), ["notes.txt"]);
    assert_eq!(shown.branch, None);
    let since = shown.since.unwrap();
    assert_eq!((&since.arm, since.started_again), (&arm, false));
    assert_eq!(shown.arms, std::slice::from_ref(&arm));
    let [env] = shown.left_out.try_into().unwrap();
    assert_eq!(
        (env.path.as_str(), env.why),
        (".env", WhyLeftOut::OftenHoldsSecrets)
    );

    fs::write(folder.join("week-1.txt"), "one\r\n2\r\n").unwrap();
    arms.app.prompt_arm(&arm, "Go on").unwrap();
    turn_ends(&arms, &arm);
    let shown = viewer.look_at(folder);
    assert_eq!(names(&shown), ["notes.txt", "week-1.txt"]);
    assert_eq!(shown.since.unwrap().at, since.at);
    let patch = viewer.patch(folder, "week-1.txt");
    assert!(patch.contains("-two\r\n+2\r\n"), "{patch}");

    let story = viewer.client.diff_story(&arms.session).unwrap();
    let told = story.main.iter().chain(&story.side_effects);
    let mut told: Vec<&str> = told
        .flat_map(|entry| &entry.paths)
        .map(String::as_str)
        .collect();
    told.sort_unstable();
    assert_eq!(told, ["notes.txt", "week-1.txt"]);
}

#[test]
fn your_own_edit_shows_right_away_and_an_ignored_one_never() {
    let course = Course::new(WRITES);
    let folder = course.folder.path();
    git(folder, &["init", "--quiet"]);
    fs::write(folder.join(".gitignore"), "out/\n").unwrap();
    let arms = course.open();
    start_and_end_the_turn(&arms);
    let viewer = Viewer::of(&arms, &arms.session);
    let before = viewer.look_at(folder);
    viewer.settle();

    let started = Instant::now();
    fs::write(folder.join("week-2/yours.txt"), "one\ntwo\n").unwrap();
    let shown = viewer.change_where(|shown| shown.files.len() == 2);
    assert!(started.elapsed() < A_SECOND, "took {:?}", started.elapsed());
    assert_eq!(names(&shown), ["notes.txt", "week-2/yours.txt"]);
    assert_eq!(
        (shown.files[1].status, shown.files[1].added),
        (FileStatus::Added, 2)
    );
    assert!(shown.revision > before.revision);

    fs::create_dir(folder.join("out")).unwrap();
    fs::write(folder.join("out/a.log"), "log\n").unwrap();
    git(folder, &["add", "--all"]);
    assert_eq!(viewer.next_change(LONGER_THAN_A_CHANGE_TAKES), None);

    fs::remove_file(folder.join("week-2/yours.txt")).unwrap();
    viewer.change_where(|shown| names(shown) == ["notes.txt"]);
    let kept = fs::read(folder.join("week-1.txt")).unwrap();
    assert_eq!(kept, b"one\r\ntwo\r\n");
}

#[test]
fn a_repo_and_a_plain_folder_both_show_and_only_the_repo_can_have_a_pull_request() {
    let course = Course::new(WRITES);
    let arms = course.agent.open_with(&[course.folder.path()]);
    let folder = course.folder.path();
    let arm = arms.start_in(super::repo_of(&arms, folder), "fake", "Explain trees");
    turn_ends(&arms, &arm);
    let in_the_repo = arms.start("fake", "Explain trees");
    turn_ends(&arms, &in_the_repo);
    let viewer = Viewer::of(&arms, &arms.session);
    let shown = viewer.look();
    let bases: Vec<bool> = shown.iter().map(|shown| shown.since.is_some()).collect();
    assert_eq!(bases, [false, true]);
    assert!(shown.iter().all(|shown| names(shown) == ["notes.txt"]));

    let drafted = arms.app.pull_requests(&arms.session).unwrap();
    let repos = drafted.draft.repos.iter();
    let worktrees: Vec<&Path> = repos.map(|repo| repo.worktree.as_path()).collect();
    assert_eq!(worktrees, [shown[0].worktree.as_path()]);
}

#[test]
fn two_sessions_in_one_folder_each_have_their_own_start() {
    let course = Course::new(WRITES);
    let folder = course.folder.path();
    let arms = course.open();
    start_and_end_the_turn(&arms);
    let other = open_another_session(&arms, folder);
    let mut its_params = arms.params(None, "fake", "Explain trees");
    its_params.session = other.clone();
    let its_arm = arms.app.start_arm(&its_params).unwrap().arm;
    turn_ends(&arms, &its_arm);
    fs::write(folder.join("week-1.txt"), "new\n").unwrap();
    let first = Viewer::of(&arms, &arms.session);
    let second = Viewer::of(&arms, &other);
    assert_eq!(names(&first.look_at(folder)), ["notes.txt", "week-1.txt"]);
    assert_eq!(names(&second.look_at(folder)), ["week-1.txt"]);
    let diff = second.client.file_diff(&other, folder, "notes.txt");
    assert!(diff.is_err());
    assert!(first.patch(folder, "notes.txt").contains("+one"));
}

#[test]
fn a_folder_thats_gone_says_so() {
    let course = Course::new(WRITES);
    let arms = course.open();
    start_and_end_the_turn(&arms);
    let viewer = Viewer::of(&arms, &arms.session);
    let folder = course.folder.path();
    viewer.look_at(folder);
    fs::remove_dir_all(folder).unwrap();
    let shown = viewer.change_where(|shown| shown.watching == Watching::Gone);
    assert!(shown.files.is_empty());
    assert_eq!(viewer.look_at(folder).watching, Watching::Gone);
    fs::create_dir(folder).unwrap();
}

#[test]
fn a_broken_store_starts_again_from_now_and_says_so() {
    let course = Course::new(&format!("{WRITES}{TURN}"));
    let arms = course.open();
    let arm = start_and_end_the_turn(&arms);
    let viewer = Viewer::of(&arms, &arms.session);
    let folder = course.folder.path();
    let before = viewer.look_at(folder);
    let store = saved_store(&course.copies(&arms.session)).unwrap();
    fs::remove_dir_all(store.join("objects")).unwrap();
    fs::create_dir(store.join("objects")).unwrap();

    fs::write(folder.join("week-1.txt"), "new\n").unwrap();
    let started_again = |shown: &Worktree| {
        shown
            .since
            .as_ref()
            .is_some_and(|since| since.started_again)
    };
    let shown = viewer.change_where(started_again);
    assert!(shown.files.is_empty(), "{shown:?}");
    assert_ne!(shown.base, before.base);
    assert_eq!(shown.since.unwrap().arm, arm);
    fs::write(folder.join("week-1.txt"), "newer\n").unwrap();
    viewer.change_where(|shown| names(shown) == ["week-1.txt"]);
}

#[test]
fn tako_reads_and_writes_no_handoff_in_your_folder() {
    let course = Course::new(WRITES);
    let folder = course.folder.path();
    let arms = course.open();
    let before = course.files();
    start_and_end_the_turn(&arms);
    let viewer = Viewer::of(&arms, &arms.session);
    viewer.look_at(folder);
    let mut after = course.files();
    after.remove(&folder.join("notes.txt"));
    assert_eq!(after, before);

    let story = "why: From your own file\nmain:\n    - notes.txt\n";
    fs::create_dir_all(folder.join(".tako/handoffs")).unwrap();
    fs::write(folder.join(".tako/handoffs/story.yaml"), story).unwrap();
    viewer.change_where(|shown| shown.files.len() == 2);
    let told = viewer.client.diff_story(&arms.session).unwrap();
    let whys: Vec<&str> = told.why.iter().map(|why| why.text.as_str()).collect();
    assert_eq!(whys, ["Explain trees"]);
}
