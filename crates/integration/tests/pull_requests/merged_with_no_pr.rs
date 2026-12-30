use tako_protocol::arm::{ArmId, NewWorktreeUpdate};
use tako_protocol::pull_request::{DeleteWorktreeParams, KeepWorktreeParams, MergedWithNoPr};
use tako_protocol::session::ConfirmedWorktree;
use tako_protocol::types::PullRequestsEnded;
use tako_protocol::worktree::{Watching, Worktree};

use super::watching::wait_until;
use super::*;

const OFTEN: Duration = Duration::from_millis(100);
const CHECKS_THE_WORKTREE: &str = "*--ignored=matching*";
const LONGEST_PRESS: Duration = Duration::from_millis(300);
const SEVERAL_LOOKS: Duration = Duration::from_secs(1);
const UNKNOWN_HOST: &str = "git@git.example.com:acme/api.git";
const GITHUB: &str = "git@github.com:acme/api.git";
const NEXT_TURN: &str = "steps:\n    - expect:\n          method: initialize\n          reply: { agentCapabilities: { loadSession: true } }\n    - expect: session/load\n    - expect: session/prompt\n    - write: { path: later.rs, text: \"two\\n\" }\n    - end_turn\n";

struct OneRepo {
    git: TestGit,
    arms: Arms,
    viewer: Client,
    repo: Repo,
    arm: ArmId,
}

impl OneRepo {
    fn new(repo: Repo, every: Duration) -> OneRepo {
        let test_git = TestGit::new();
        let home = Arc::new(TempHome::new());
        let writer = FakeAgent {
            name: "writer",
            script: ONE_TURN,
            extra: "",
        };
        write_agents(home.path(), Path::new(FAKE_AGENT), &[writer]);
        let takod = TestTakod::start_shared(home, |config| {
            config.app_rule = AppRule::ThisProcess;
            config.shipped_agents = Vec::new();
            config.git = test_git.program();
            config.poll_pull_requests_every = every;
        });
        let arms = Arms::open(takod, &[&repo.path()]);
        let viewer = arms.takod.connect_as(ClientKind::Test);
        let arm = arms.start("writer", "Retry failed uploads");
        let started: ArmStarted = arms.next_of(method::ARM_STARTED, &arm);
        let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
        let branch = git(&started.folder, &["branch", "--show-current"]);
        OneRepo {
            git: test_git,
            arms,
            viewer,
            repo: Repo {
                worktree: started.folder,
                branch,
                ..repo
            },
            arm,
        }
    }

    fn on_an_unknown_host(every: Duration) -> OneRepo {
        OneRepo::new(Repo::new("retry", UNKNOWN_HOST), every)
    }

    fn with_no_remote(every: Duration) -> OneRepo {
        let repo = Repo::new("retry", UNKNOWN_HOST);
        git(&repo.path(), &["remote", "remove", "origin"]);
        OneRepo::new(repo, every)
    }

    fn commit(&self, message: &str) {
        git(&self.repo.worktree, &["add", "--all"]);
        git(&self.repo.worktree, &["commit", "-q", "-m", message]);
    }

    fn merge(&self, options: &[&str]) {
        let branch = git(&self.repo.worktree, &["branch", "--show-current"]);
        let args = [&["merge", "-q"], options, &[branch.as_str()]].concat();
        git(&self.repo.path(), &args);
    }

    fn open_the_session(&self) -> Worktree {
        let session = &self.arms.session;
        let watched = self.viewer.watch_worktrees(Some(session)).unwrap();
        watched.worktrees.into_iter().next().unwrap()
    }

    fn state(&self) -> PullRequests {
        self.viewer.pull_requests(&self.arms.session).unwrap()
    }

    fn merged(&self) -> Vec<MergedWithNoPr> {
        self.state().merged_with_no_pr
    }

    fn how_it_ended(&self) -> Option<PullRequestsEnded> {
        let sessions = self.viewer.list_sessions().unwrap().sessions;
        sessions.into_iter().next().unwrap().pull_requests_ended
    }

    fn is_removed(&self) -> bool {
        fs::read_dir(&self.repo.worktree).is_ok_and(|mut entries| entries.next().is_none())
    }

    fn wait_until_removed(&self) {
        wait_until("the worktree is removed", || self.is_removed());
    }

    fn wait_until_found(&self) {
        wait_until("tako finds the merge", || !self.merged().is_empty());
    }

    fn keep_the_worktree(&self) {
        let kept = self.viewer.keep_worktree(&KeepWorktreeParams {
            session: self.arms.session.clone(),
            worktree: self.repo.worktree.clone(),
        });
        assert_eq!(kept.unwrap().left_worktrees, []);
    }

    fn stays_as_it_is(&self) {
        self.open_the_session();
        std::thread::sleep(SEVERAL_LOOKS);
        assert_eq!(self.merged(), []);
        assert_eq!(self.how_it_ended(), None);
        assert!(!self.is_removed());
    }

    fn go_on(&self) -> NewWorktreeUpdate {
        let script = tako_integration::arms::script_path(self.arms.takod.home(), "writer");
        fs::write(script, NEXT_TURN).unwrap();
        let prompt = "Also retry deletes";
        self.viewer.prompt_arm(&self.arm, prompt).unwrap();
        let _: ArmTurnEnded = self.arms.next_of(method::ARM_TURN_ENDED, &self.arm);
        let updates = self.viewer.arm_history(&self.arm).unwrap().updates;
        updates.iter().find_map(NewWorktreeUpdate::of).unwrap()
    }
}

fn head_of(folder: &Path) -> String {
    git(folder, &["rev-parse", "HEAD"])
}

#[test]
fn opening_the_session_finds_the_branch_you_merged() {
    let setup = OneRepo::on_an_unknown_host(SELDOM);
    setup.commit("Retry");
    setup.merge(&["--no-ff", "-m", "Merge"]);
    assert_eq!(setup.merged(), []);
    let before = setup.open_the_session();
    setup.wait_until_removed();
    let merged = MergedWithNoPr {
        worktree: setup.repo.worktree.clone(),
        repo: before.repo.clone(),
        base: "main".to_string(),
    };
    wait_until("the state says so", || setup.merged() == [merged.clone()]);
    assert_eq!(setup.how_it_ended().unwrap().how, PullRequestEnd::Merged);
    let list = ["for-each-ref", "--format=%(refname:short)", "refs/heads"];
    wait_until("the branch is gone", || {
        git(&setup.repo.path(), &list) == "main"
    });
    let after = setup.open_the_session();
    assert_eq!(after.watching, Watching::Merged);
    assert_eq!((after.head, after.base), (before.head, before.base));
    let paths = after.files.iter().map(|file| file.path.as_str());
    assert_eq!(paths.collect::<Vec<_>>(), ["client.rs"]);
}

#[test]
fn a_merge_your_repo_knows_from_the_remote_counts() {
    let setup = OneRepo::on_an_unknown_host(OFTEN);
    setup.commit("Retry");
    let on_the_remote = "refs/remotes/origin/main";
    let branch = &setup.repo.branch;
    git(&setup.repo.path(), &["update-ref", on_the_remote, branch]);
    setup.open_the_session();
    setup.wait_until_removed();
}

#[test]
fn a_branch_with_no_commits_of_its_own_stays() {
    let setup = OneRepo::with_no_remote(OFTEN);
    fs::write(setup.repo.path().join("theirs.txt"), "theirs\n").unwrap();
    git(&setup.repo.path(), &["add", "--all"]);
    git(&setup.repo.path(), &["commit", "-q", "-m", "Theirs"]);
    git(&setup.repo.worktree, &["merge", "-q", "--ff-only", "main"]);
    setup.stays_as_it_is();
}

#[test]
fn a_squash_merge_stays() {
    let setup = OneRepo::with_no_remote(OFTEN);
    setup.commit("Retry");
    setup.merge(&["--squash"]);
    git(&setup.repo.path(), &["commit", "-q", "-m", "Squashed"]);
    setup.stays_as_it_is();
}

#[test]
fn a_repo_on_github_waits_for_its_pull_request() {
    let setup = OneRepo::new(Repo::new("retry", GITHUB), OFTEN);
    setup.commit("Retry");
    setup.merge(&["--ff-only"]);
    setup.stays_as_it_is();
}

#[test]
fn work_that_isnt_committed_stays_until_you_delete_it() {
    let setup = OneRepo::with_no_remote(OFTEN);
    setup.commit("Retry");
    setup.merge(&["--ff-only"]);
    fs::write(setup.repo.worktree.join("client.rs"), "one\ntwo\n").unwrap();
    setup.open_the_session();
    wait_until("tako leaves the worktree", || {
        !setup.state().left_worktrees.is_empty()
    });
    let state = setup.state();
    assert_eq!(state.left_worktrees[0].files, ["client.rs"]);
    assert_eq!(state.draft.repos, []);
    let deleted = setup.viewer.delete_worktree(&DeleteWorktreeParams {
        session: setup.arms.session.clone(),
        discard: ConfirmedWorktree {
            worktree: setup.repo.worktree.clone(),
            revision: state.left_worktrees[0].revision,
        },
    });
    assert_eq!(deleted.unwrap().left_worktrees, []);
    assert!(setup.is_removed());
}

#[test]
fn a_worktree_you_keep_isnt_asked_about_until_the_next_merge() {
    let setup = OneRepo::with_no_remote(OFTEN);
    setup.commit("Retry");
    setup.merge(&["--ff-only"]);
    let new_file = setup.repo.worktree.join("notes.txt");
    fs::write(&new_file, "yours\n").unwrap();
    setup.open_the_session();
    let is_asked = || !setup.state().left_worktrees.is_empty();
    wait_until("tako asks", is_asked);
    setup.keep_the_worktree();
    std::thread::sleep(SEVERAL_LOOKS);
    assert!(!is_asked() && new_file.exists());

    setup.commit("Notes");
    wait_until("the new commit isn't merged", || setup.merged().is_empty());
    assert_eq!(setup.how_it_ended(), None);
    setup.merge(&["--ff-only"]);
    setup.wait_until_removed();
}

#[test]
fn a_worktree_you_keep_while_tako_looks_at_it_isnt_asked_about_again() {
    let setup = OneRepo::with_no_remote(OFTEN);
    setup.commit("Retry");
    setup.merge(&["--ff-only"]);
    let new_file = setup.repo.worktree.join("notes.txt");
    fs::write(&new_file, "yours\n").unwrap();
    setup.open_the_session();
    let is_asked = || !setup.state().left_worktrees.is_empty();
    wait_until("tako asks", is_asked);
    setup.git.hold_still(CHECKS_THE_WORKTREE);
    wait_until("tako looks at the worktree", || setup.git.is_held());
    std::thread::scope(|threads| {
        let pressed = threads.spawn(|| setup.keep_the_worktree());
        std::thread::sleep(LONGEST_PRESS);
        setup.git.let_go();
        pressed.join().unwrap();
    });
    std::thread::sleep(SEVERAL_LOOKS);
    assert!(!is_asked() && new_file.exists());
}

#[test]
fn a_merge_you_undo_doesnt_count_anymore() {
    let setup = OneRepo::with_no_remote(OFTEN);
    setup.commit("Retry");
    setup.merge(&["--ff-only"]);
    fs::write(setup.repo.worktree.join("notes.txt"), "yours\n").unwrap();
    setup.open_the_session();
    setup.wait_until_found();
    git(&setup.repo.path(), &["reset", "-q", "--hard", "HEAD~1"]);
    wait_until("the merge is gone", || setup.merged().is_empty());
    assert_eq!(setup.state().left_worktrees, []);
    fs::remove_file(setup.repo.worktree.join("notes.txt")).unwrap();
    setup.stays_as_it_is();
}

#[test]
fn a_new_prompt_starts_from_the_main_on_your_mac_and_its_merge_is_found_too() {
    let setup = OneRepo::with_no_remote(OFTEN);
    setup.commit("Retry");
    setup.merge(&["--no-ff", "-m", "Merge"]);
    setup.open_the_session();
    setup.wait_until_removed();
    let new = setup.go_on();
    assert_eq!(new.base, "main");
    assert!(new.is_newest && !new.had_a_pull_request);
    let worktree = &setup.repo.worktree;
    assert_eq!(head_of(worktree), head_of(&setup.repo.path()));
    wait_until("the merge is over", || setup.merged().is_empty());
    assert_eq!(setup.how_it_ended(), None);

    setup.commit("Later");
    setup.merge(&["--ff-only"]);
    setup.wait_until_removed();
    assert_eq!(setup.merged()[0].base, "main");
}

#[test]
fn a_new_prompt_keeps_a_merge_you_didnt_push() {
    let setup = OneRepo::on_an_unknown_host(OFTEN);
    setup.commit("Retry");
    setup.merge(&["--no-ff", "-m", "Merge"]);
    setup.open_the_session();
    setup.wait_until_removed();
    let new = setup.go_on();
    assert!(new.is_newest && !new.had_a_pull_request);
    let main = head_of(&setup.repo.path());
    assert_eq!(head_of(&setup.repo.worktree), main);
    let on_the_remote = git(&setup.repo.path(), &["rev-parse", "origin/main"]);
    assert_ne!(on_the_remote, main);
}
