use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::Value;
use tako_protocol::arm::{ArmFailed, ArmId};
use tako_protocol::method;
use tako_protocol::session::SessionArm;
use tako_protocol::types::SessionSummary;
use tako_testkit::TempHome;
use takod::Config;

use crate::TestTakod;
use crate::arms::{Arms, FakeAgent, script_path, write_agents};
use crate::git::repo_with_readme;

pub const AGENT: &str = "fake";
const LOG: &str = "requests.jsonl";
const WRAPPED: &str = "wrapped-agent";

pub const LOADS: &str = "steps:\n    - expect:\n          method: initialize\n          reply: { agentCapabilities: { loadSession: true } }\n";
pub const NEW: &str = "    - expect: session/new\n";
pub const TURN: &str = "    - expect: session/prompt\n    - text: Done\n    - end_turn\n";
pub const CRASH: &str = "    - expect: session/prompt\n    - crash\n";
pub const CRASH_AFTER_AN_UPDATE: &str =
    "    - expect: session/prompt\n    - text: Reading\n    - crash\n";

pub struct OneAgent {
    pub home: Arc<TempHome>,
    pub repo: tempfile::TempDir,
}

impl OneAgent {
    pub fn new(program: &Path, script: &str) -> OneAgent {
        OneAgent::with_profile(program, script, "")
    }

    pub fn with_profile(program: &Path, script: &str, extra: &str) -> OneAgent {
        let home = Arc::new(TempHome::new());
        let agent = FakeAgent {
            name: AGENT,
            script: "steps: []\n",
            extra,
        };
        write_agents(home.path(), program, &[agent]);
        let one = OneAgent {
            home,
            repo: repo_with_readme("# api\n"),
        };
        one.write_script(script);
        one
    }

    pub fn crashed(program: &Path, script: &str) -> (OneAgent, Arms, ArmId) {
        let agent = OneAgent::new(program, script);
        let arms = agent.open();
        let arm = arms.start(AGENT, "Fix the bug");
        let _: ArmFailed = arms.next_of(method::ARM_FAILED, &arm);
        (agent, arms, arm)
    }

    pub fn write_script(&self, script: &str) {
        let log = serde_json::to_string(&self.log()).unwrap();
        fs::write(
            script_path(self.home.path(), AGENT),
            format!("log: {log}\n{script}"),
        )
        .unwrap();
    }

    pub fn open(&self) -> Arms {
        self.open_with(&[])
    }

    pub fn open_with(&self, more_folders: &[&Path]) -> Arms {
        self.open_in(&[&[self.repo.path()], more_folders].concat())
    }

    pub fn open_in(&self, folders: &[&Path]) -> Arms {
        self.open_with_config(folders, |_| ())
    }

    pub fn open_with_config(&self, folders: &[&Path], change: impl FnOnce(&mut Config)) -> Arms {
        let takod = TestTakod::start_shared(Arc::clone(&self.home), |config| {
            config.shipped_agents = Vec::new();
            change(config);
        });
        Arms::open(takod, folders)
    }

    pub fn requests(&self) -> Vec<Value> {
        fs::read_to_string(self.log())
            .unwrap_or_default()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    pub fn methods(&self) -> Vec<String> {
        self.requests()
            .iter()
            .map(|request| request["method"].as_str().unwrap().to_string())
            .collect()
    }

    pub fn prompts_sent(&self) -> Vec<String> {
        self.requests()
            .iter()
            .filter(|request| request["method"] == "session/prompt")
            .map(|request| text_of(&request["params"]["prompt"][0]))
            .collect()
    }

    pub fn session_file(&self, arms: &Arms) -> PathBuf {
        self.home
            .path()
            .join("sessions")
            .join(format!("{}.yaml", arms.session))
    }

    pub fn saved(&self, arms: &Arms) -> String {
        fs::read_to_string(self.session_file(arms)).unwrap()
    }

    fn log(&self) -> PathBuf {
        self.home.path().join(LOG)
    }
}

pub fn wrapped_agent(folder: &Path, fake_agent: &str, first: &str) -> PathBuf {
    let path = folder.join(WRAPPED);
    let script = format!("#!/bin/sh\n{first}\nexec '{fake_agent}' \"$@\"\n");
    fs::write(&path, script).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    path
}

pub fn agent_that_changes_config_as_it_ends(
    folder: &Path,
    fake_agent: &str,
    changed: &str,
) -> PathBuf {
    let path = folder.join(WRAPPED);
    let script = format!(
        "#!/bin/sh\n'{fake_agent}' \"$@\"\n[ ! -e {changed}.next ] || /bin/mv {changed}.next {changed}\n"
    );
    fs::write(&path, script).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    path
}

pub fn written_pid(program: &Path) -> i32 {
    let file = program.with_file_name(format!("{WRAPPED}.pid"));
    fs::read_to_string(file).unwrap().trim().parse().unwrap()
}

pub fn texts(updates: &[Value]) -> Vec<String> {
    updates
        .iter()
        .map(|update| match update["content"]["text"].as_str() {
            Some(text) => text.to_string(),
            None => update["sessionUpdate"].as_str().unwrap().to_string(),
        })
        .collect()
}

pub fn text_of(content: &Value) -> String {
    content["text"].as_str().unwrap().to_string()
}

pub fn listed_arm(arms: &Arms, arm: &ArmId) -> SessionArm {
    let session = arms.app.get_session(&arms.session).unwrap();
    session
        .arms
        .into_iter()
        .find(|listed| listed.arm == *arm)
        .unwrap()
}

pub fn listed_session(arms: &Arms) -> SessionSummary {
    let sessions = arms.app.list_sessions().unwrap().sessions;
    sessions
        .into_iter()
        .find(|listed| listed.session == arms.session)
        .unwrap()
}
