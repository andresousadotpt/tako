use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use tako_integration::TestTakod;
use tako_integration::arms::{Arms, FakeAgent, write_agents};
use tako_protocol::Client;
use tako_protocol::arm::{ArmStarted, ArmTurnEnded};
use tako_protocol::method;
use tako_protocol::pull_request::{
    DraftChange, LfsServer, OpenedPullRequest, PullRequestEditParams, PullRequestEnd,
    PullRequestOpenParams, PullRequests,
};
use tako_protocol::types::ClientKind;
use tako_testkit::TempHome;
use takod::agents::env::AgentEnvSetup;
use takod::app_check::AppRule;

use super::clone::{SignedInGit, YourClone};
use super::host::wait_until;

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");
const ONE_TURN: &str = "steps:\n    - expect: initialize\n    - expect: session/new\n    - expect: session/prompt\n    - write: { path: client.rs, text: \"one\\n\" }\n    - end_turn\n";
const POLLS_EVERY: Duration = Duration::from_secs(5);
pub const TITLE: &str = "Retry failed uploads";

pub struct Work {
    arms: Arms,
    viewer: Client,
    worktree: PathBuf,
}

impl Work {
    pub fn by_an_arm_in(clone: &YourClone, git: &SignedInGit) -> Work {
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
            config.git = git.program();
            config.gh = "gh".into();
            config.glab = "glab".into();
            config.agent_env = AgentEnvSetup {
                launch_path: env::var_os("PATH").unwrap(),
                ..AgentEnvSetup::default()
            };
            config.poll_pull_requests_every = POLLS_EVERY;
        });
        let arms = Arms::open(takod, &[clone.path()]);
        let viewer = arms.takod.connect_as(ClientKind::Test);
        let repo = viewer.identify_repo(clone.path().to_path_buf());
        let arm = arms.start_in(repo.unwrap().repo, "writer", TITLE);
        let started: ArmStarted = arms.next_of(method::ARM_STARTED, &arm);
        let _: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
        Work {
            arms,
            viewer,
            worktree: started.folder,
        }
    }

    fn state(&self) -> PullRequests {
        self.viewer.pull_requests(&self.arms.session).unwrap()
    }

    pub fn push_and_open(&self) -> OpenedPullRequest {
        let edit = PullRequestEditParams {
            session: self.arms.session.clone(),
            change: DraftChange::Summary {
                text: TITLE.to_string(),
            },
        };
        let draft = self.viewer.edit_pull_requests(&edit).unwrap().draft;
        assert_eq!(draft.repos[0].lfs_server, LfsServer::None);
        let open = PullRequestOpenParams {
            session: self.arms.session.clone(),
            revision: draft.revision,
            passed_secrets: Vec::new(),
        };
        self.viewer.open_pull_requests(&open).unwrap();
        wait_until("tako is done", || !self.state().sending);
        let mut done = self.state();
        assert_eq!(done.draft.repos[0].failed, None);
        let opened = done.pull_requests.remove(0);
        println!("opened {}", opened.url);
        opened
    }

    pub fn wait_for_the_checks_of(&self, opened: &OpenedPullRequest) {
        wait_until("tako reads the checks", || {
            let checks = self.state().host_checks;
            checks.iter().any(|checks| checks.url == opened.url)
        });
    }

    pub fn wait_until_it_ended(&self, how: PullRequestEnd) {
        wait_until("tako sees that it ended", || {
            let sessions = self.viewer.list_sessions().unwrap().sessions;
            let mut ended = sessions
                .iter()
                .filter_map(|one| one.pull_requests_ended.as_ref());
            ended.any(|ended| ended.how == how)
        });
    }

    pub fn wait_until_the_worktree_is_gone(&self) {
        wait_until("tako removes the worktree", || {
            fs::read_dir(&self.worktree).map_or(true, |mut files| files.next().is_none())
        });
    }
}
