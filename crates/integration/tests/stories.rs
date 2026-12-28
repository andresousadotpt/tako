use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tako_integration::arms::{Arms, FakeAgent, params, rpc_error, write_agents};
use tako_integration::git::repo_with_readme;
use tako_integration::{TestTakod, WAIT};
use tako_protocol::arm::{ArmStarted, ArmTurnEnded};
use tako_protocol::storage::RepoId;
use tako_protocol::story::{DiffStory, StoryChanged, StoryEntry, WhyFrom};
use tako_protocol::types::{ClientKind, SessionId};
use tako_protocol::{Client, code, method};
use tako_testkit::TempHome;

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");
const ONE_TURN: &str = "steps:\n    - expect: initialize\n    - expect: session/new\n    - expect: session/prompt\n    - write: { path: client.rs, text: \"one\\ntwo\\n\" }\n    - write: { path: index.rs, text: \"one\\n\" }\n    - write: { path: client_test.rs, text: \"one\\ntwo\\nthree\\n\" }\n    - end_turn\n";
const STORY_FILE: &str = ".tako/handoffs/story.yaml";
const A_SECOND: Duration = Duration::from_secs(1);
const LONGER_THAN_A_CHANGE_TAKES: Duration = Duration::from_millis(1500);

struct Setup {
    arms: Arms,
    viewer: Client,
    repos: Vec<tempfile::TempDir>,
}

impl Setup {
    fn with_repos(count: usize) -> Setup {
        let repos: Vec<tempfile::TempDir> = (0..count)
            .map(|number| repo_with_readme(&format!("# repo {number}\n")))
            .collect();
        let home = Arc::new(TempHome::new());
        let agent = FakeAgent {
            name: "fake",
            script: ONE_TURN,
            extra: "",
        };
        write_agents(home.path(), Path::new(FAKE_AGENT), &[agent]);
        let takod = TestTakod::start_shared(home, |config| config.shipped_agents = Vec::new());
        let folders: Vec<&Path> = repos.iter().map(tempfile::TempDir::path).collect();
        let arms = Arms::open(takod, &folders);
        Setup {
            viewer: arms.takod.connect_as(ClientKind::Test),
            arms,
            repos,
        }
    }

    fn run(&self, repo: usize, prompt: &str) -> PathBuf {
        let repo = Some(self.repo_id(repo));
        let arm = self.arms.start_in(repo, "fake", prompt);
        let started: ArmStarted = self.arms.next_of(method::ARM_STARTED, &arm);
        let _: ArmTurnEnded = self.arms.next_of(method::ARM_TURN_ENDED, &arm);
        started.folder
    }

    fn repo_id(&self, repo: usize) -> RepoId {
        let folder = self.repos[repo].path().to_path_buf();
        self.viewer.identify_repo(folder).unwrap().repo.unwrap()
    }

    fn story(&self) -> DiffStory {
        self.viewer.diff_story(&self.arms.session).unwrap()
    }

    fn view(&self) {
        self.viewer
            .watch_worktrees(Some(&self.arms.session))
            .unwrap();
        while self.next_method(LONGER_THAN_A_CHANGE_TAKES).is_some() {}
    }

    fn next_method(&self, limit: Duration) -> Option<String> {
        let notification = self.viewer.notifications().recv_timeout(limit).ok()?;
        Some(notification.method)
    }

    fn next_story_after(&self, before: &DiffStory) -> StoryChanged {
        loop {
            let notification = self.viewer.notifications().recv_timeout(WAIT).unwrap();
            assert_eq!(notification.method, method::STORY_CHANGED);
            let changed: StoryChanged = params(&notification);
            if changed.revision > before.revision {
                return changed;
            }
        }
    }
}

fn paths(entries: &[StoryEntry]) -> Vec<String> {
    entries.iter().map(|entry| entry.paths.join(" ")).collect()
}

fn whys(story: &DiffStory) -> Vec<(&str, WhyFrom)> {
    story
        .why
        .iter()
        .map(|why| (why.text.as_str(), why.from))
        .collect()
}

#[test]
fn a_change_with_no_story_file_gets_an_order_and_your_first_prompt() {
    let setup = Setup::with_repos(1);
    let worktree = setup.run(0, "Retry failed writes");
    let story = setup.story();
    assert_eq!(paths(&story.main), ["client.rs"]);
    assert_eq!(paths(&story.side_effects), ["index.rs", "client_test.rs"]);
    assert_eq!(story.main[0].worktree, worktree);
    assert_eq!(story.main[0].repo, setup.repo_id(0));
    assert_eq!(whys(&story), [("Retry failed writes", WhyFrom::Prompt)]);
    assert_eq!(setup.story(), story);
    setup.run(0, "Now the docs");
    assert_eq!(
        whys(&setup.story()),
        [("Retry failed writes", WhyFrom::Prompt)]
    );
}

#[test]
fn the_file_that_others_use_becomes_the_main_change_after_an_edit() {
    let setup = Setup::with_repos(1);
    let worktree = setup.run(0, "Retry failed writes");
    setup.view();
    assert_eq!(paths(&setup.story().main), ["client.rs"]);
    let code = [
        ("index.rs", "fn retry() {}\n"),
        ("client.rs", "fn main() {\n    retry();\n}\n"),
    ];
    for (path, text) in code {
        fs::write(worktree.join(path), text).unwrap();
    }
    while paths(&setup.story().main) != ["index.rs"] {
        assert!(setup.next_method(WAIT).is_some(), "{:?}", setup.story());
    }
    let side_effects = paths(&setup.story().side_effects);
    assert_eq!(side_effects, ["client.rs", "client_test.rs"]);
}

#[test]
fn a_story_file_changes_the_story_in_under_a_second() {
    let setup = Setup::with_repos(1);
    let worktree = setup.run(0, "Retry failed writes");
    setup.view();
    let before = setup.story();
    let text = "why: Writes failed on Wi-Fi.\nmain: [index.rs]\n";
    let written = Instant::now();
    fs::write(worktree.join(STORY_FILE), text).unwrap();
    let changed = setup.next_story_after(&before);
    assert!(written.elapsed() < A_SECOND, "{:?}", written.elapsed());
    let story = setup.story();
    assert_eq!(paths(&story.main), ["index.rs"]);
    assert_eq!(whys(&story), [("Writes failed on Wi-Fi.", WhyFrom::Writer)]);
    assert_eq!(changed.session, setup.arms.session);
    assert_eq!(changed.revision, story.revision);
    assert_eq!(setup.next_method(LONGER_THAN_A_CHANGE_TAKES), None);
}

#[test]
fn a_story_file_that_doesnt_parse_counts_as_none() {
    let setup = Setup::with_repos(1);
    let worktree = setup.run(0, "Retry failed writes");
    fs::write(worktree.join(STORY_FILE), "main: [").unwrap();
    let story = setup.story();
    assert_eq!(paths(&story.main), ["client.rs"]);
    assert_eq!(whys(&story), [("Retry failed writes", WhyFrom::Prompt)]);
}

#[test]
fn two_repos_share_one_story_and_one_can_have_only_side_effects() {
    let setup = Setup::with_repos(2);
    let second = setup.run(1, "Retry failed writes");
    let first = setup.run(0, "Send the header");
    let story = setup.story();
    let main: Vec<&PathBuf> = story.main.iter().map(|entry| &entry.worktree).collect();
    assert_eq!(main, [&first, &second]);
    fs::write(first.join(STORY_FILE), "side_effects: [index.rs]").unwrap();
    let story = setup.story();
    let main: Vec<&PathBuf> = story.main.iter().map(|entry| &entry.worktree).collect();
    assert_eq!(main, [&second]);
    assert_eq!(story.side_effects[0].paths, ["index.rs"]);
    assert_eq!(story.side_effects[0].worktree, first);
}

#[test]
fn a_session_with_no_arm_has_an_empty_story() {
    let setup = Setup::with_repos(1);
    let story = setup.story();
    assert!(story.why.is_empty() && story.main.is_empty() && story.side_effects.is_empty());
}

#[test]
fn a_session_takod_doesnt_know_is_not_found() {
    let setup = Setup::with_repos(1);
    let unknown = SessionId("gone".to_string());
    let error = rpc_error(setup.viewer.diff_story(&unknown));
    assert_eq!(error.code, code::NOT_FOUND);
}
