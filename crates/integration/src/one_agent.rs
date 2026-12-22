use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::Value;
use tako_protocol::arm::ArmId;
use tako_protocol::session::SessionArm;
use tako_protocol::types::SessionSummary;
use tako_testkit::TempHome;

use crate::TestTakod;
use crate::arms::{Arms, FakeAgent, script_path, write_agents};
use crate::git::repo_with_readme;

const AGENT: &str = "fake";
const LOG: &str = "requests.jsonl";

pub struct OneAgent {
    pub home: Arc<TempHome>,
    pub repo: tempfile::TempDir,
}

impl OneAgent {
    pub fn new(program: &Path, script: &str) -> OneAgent {
        let home = Arc::new(TempHome::new());
        let agent = FakeAgent {
            name: AGENT,
            script: "steps: []\n",
            extra: "",
        };
        write_agents(home.path(), program, &[agent]);
        let one = OneAgent {
            home,
            repo: repo_with_readme("# api\n"),
        };
        one.write_script(script);
        one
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
        let takod = TestTakod::start_shared(Arc::clone(&self.home), |config| {
            config.shipped_agents = Vec::new();
        });
        Arms::open(takod, &[self.repo.path()])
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
