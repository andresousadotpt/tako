use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Instant;

use serde::de::DeserializeOwned;
use serde_json::Value;
use tako_protocol::arm::{ArmId, ArmStartParams};
use tako_protocol::model::ModelSetting;
use tako_protocol::storage::RepoId;
use tako_protocol::types::{ClientKind, SessionId, SessionOpenParams};
use tako_protocol::{CallError, Client, Notification, Outcome, RpcError};
use tako_testkit::fake_agent::FakeAgentProfile;

use crate::{Connect, TestTakod, WAIT, next_request};

pub struct FakeAgent<'a> {
    pub name: &'a str,
    pub script: &'a str,
    pub extra: &'a str,
}

pub struct Arms<D = TestTakod> {
    pub takod: D,
    pub app: Client,
    pub session: SessionId,
}

pub fn script_path(home: &Path, agent: &str) -> PathBuf {
    home.join(format!("{agent}-script.yaml"))
}

pub fn write_agents(home: &Path, program: &Path, agents: &[FakeAgent]) {
    let profiles: Vec<(&str, String)> = agents
        .iter()
        .map(|agent| (agent.name, agent_profile(home, program, agent)))
        .collect();
    for (name, yaml) in profiles {
        fs::write(home.join("agents").join(format!("{name}.yaml")), yaml).unwrap();
    }
}

fn agent_profile(home: &Path, program: &Path, agent: &FakeAgent) -> String {
    let script = script_path(home, agent.name);
    fs::write(&script, agent.script).unwrap();
    let profile = FakeAgentProfile::write(home, program, &script).unwrap();
    let yaml = fs::read_to_string(&profile.path).unwrap();
    fs::remove_file(&profile.path).unwrap();
    yaml.replace("name: fake", &format!("name: {}", agent.name)) + agent.extra
}

impl<D: Connect> Arms<D> {
    pub fn open(takod: D, folders: &[&Path]) -> Arms<D> {
        Arms::open_with_model(takod, folders, None)
    }

    pub fn open_with_model(takod: D, folders: &[&Path], model: Option<ModelSetting>) -> Arms<D> {
        let app = takod.connect_as(ClientKind::App);
        let test = takod.connect_as(ClientKind::Test);
        let params = SessionOpenParams {
            folders: folders.iter().map(|folder| folder.to_path_buf()).collect(),
            model,
            new: false,
        };
        let opening = thread::spawn(move || test.open_session_with(&params).unwrap().session);
        let show = next_request(&app);
        app.respond(show.id, Outcome::Success(Value::Object(Default::default())))
            .unwrap();
        let session = opening.join().unwrap();
        Arms {
            takod,
            app,
            session,
        }
    }

    pub fn start(&self, agent: &str, prompt: &str) -> ArmId {
        self.start_in(None, agent, prompt)
    }

    pub fn start_in(&self, repo: Option<RepoId>, agent: &str, prompt: &str) -> ArmId {
        let params = self.params(repo, agent, prompt);
        self.app.start_arm(&params).expect("arm.start failed").arm
    }

    pub fn params(&self, repo: Option<RepoId>, agent: &str, prompt: &str) -> ArmStartParams {
        ArmStartParams {
            session: self.session.clone(),
            repo,
            agent: agent.to_string(),
            prompt: prompt.to_string(),
            worktree_of: None,
            model: None,
            arm_file: None,
            open_file: None,
            learn: None,
        }
    }

    pub fn next(&self, method: &str) -> Notification {
        self.next_where(|notification| notification.method == method)
    }

    pub fn next_of<T: DeserializeOwned>(&self, method: &str, arm: &ArmId) -> T {
        let notification = self.next_where(|notification| {
            notification.method == method && arm_of(notification) == Some(arm.0.as_str())
        });
        params(&notification)
    }

    pub fn each_of<T: DeserializeOwned>(&self, method: &str, arms: &[&ArmId]) -> Vec<T> {
        let mut found: Vec<Option<T>> = arms.iter().map(|_| None).collect();
        while found.iter().any(Option::is_none) {
            let notification = self.next_where(|notification| {
                notification.method == method
                    && arms
                        .iter()
                        .zip(&found)
                        .any(|(arm, seen)| seen.is_none() && arm_of(notification) == Some(&arm.0))
            });
            let position = arms
                .iter()
                .position(|arm| arm_of(&notification) == Some(&arm.0));
            if let Some(position) = position {
                found[position] = Some(params(&notification));
            }
        }
        found.into_iter().flatten().collect()
    }

    pub fn next_where(&self, wanted: impl Fn(&Notification) -> bool) -> Notification {
        self.until(wanted).pop().unwrap()
    }

    pub fn until(&self, wanted: impl Fn(&Notification) -> bool) -> Vec<Notification> {
        let started = Instant::now();
        let mut seen = Vec::new();
        loop {
            let left = WAIT.saturating_sub(started.elapsed());
            let notification = self
                .app
                .notifications()
                .recv_timeout(left)
                .unwrap_or_else(|error| panic!("no notification in time: {error}. Saw {seen:?}"));
            let found = wanted(&notification);
            seen.push(notification);
            if found {
                return seen;
            }
        }
    }
}

pub fn arm_of(notification: &Notification) -> Option<&str> {
    notification.params.as_ref()?.get("arm")?.as_str()
}

pub fn params<T: DeserializeOwned>(notification: &Notification) -> T {
    serde_json::from_value(notification.params.clone().unwrap()).unwrap()
}

pub fn rpc_error(result: Result<impl std::fmt::Debug, CallError>) -> RpcError {
    match result {
        Err(CallError::Rpc(error)) => error,
        other => panic!("expected an error from takod, got {other:?}"),
    }
}
