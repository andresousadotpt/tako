use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

use sha2::{Digest, Sha256};
use tako_integration::TestTakod;
use tako_integration::arms::{Arms, rpc_error};
use tako_integration::git::repo_with_readme;
use tako_integration::no_downloads::NoDownloads;
use tako_integration::one_agent::{LOADS, NEW, TURN, listed_arm};
use tako_protocol::agent::{AgentFetching, AgentState};
use tako_protocol::arm::{AgentNotReadyData, ArmFailed, ArmId, ArmParams, ArmTurnEnded};
use tako_protocol::session::ArmState;
use tako_protocol::{code, method};
use tako_testkit::TempHome;
use takod::agents::adapter::Contents;
use takod::agents::installer::{InstallError, Installer, Job, LockState};

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");
const TARBALL: &[u8] = b"a tarball fixture";
const PROMPT: &str = "Add retry to the sync client.";

type Install = Result<(), InstallError>;

#[derive(Debug)]
struct Npm {
    answers: Mutex<Receiver<Install>>,
    installed: Mutex<Vec<Contents>>,
}

impl Installer for Npm {
    fn read(&self, url: &str, job: &Job) -> Result<String, InstallError> {
        NoDownloads.read(url, job)
    }

    fn size(&self, _url: &str, _job: &Job) -> Option<u64> {
        None
    }

    fn make_lock(&self, folder: &Path, job: &Job) -> Install {
        NoDownloads.make_lock(folder, job)
    }

    fn download(&self, _url: &str, to: &Path, _job: &Job) -> Install {
        fs::write(to, TARBALL).map_err(|error| error.to_string().into())
    }

    fn install(&self, folder: &Path, _lock: LockState, contents: Contents, _job: &Job) -> Install {
        self.installed.lock().unwrap().push(contents);
        let package = folder.join("node_modules/@acme/agent-acp");
        fs::create_dir_all(&package).unwrap();
        fs::write(package.join("index.js"), "run()\n").unwrap();
        fs::write(package.join("package.json"), r#"{"bin": "index.js"}"#).unwrap();
        self.answers.lock().unwrap().recv().unwrap_or(Ok(()))
    }
}

struct Mac {
    arms: Arms,
    npm: Arc<Npm>,
    answer: Sender<Install>,
    bin: PathBuf,
    _repo: tempfile::TempDir,
}

fn program(bin: &Path, name: &str, body: &str) {
    use std::os::unix::fs::PermissionsExt;
    let path = bin.join(name);
    fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
}

fn mac_with(your_agent: Option<&str>) -> Mac {
    let home = TempHome::new();
    let bin = home.path().join("bin");
    fs::create_dir_all(&bin).unwrap();
    fs::create_dir_all(home.path().join("agents")).unwrap();
    let script = home.path().join("script.yaml");
    fs::write(&script, format!("{LOADS}{NEW}{TURN}")).unwrap();
    let node = format!(
        "printf %s \"$ACME_PATH\" > '{}'\nexec '{FAKE_AGENT}' '{}'",
        bin.join("handed-over").display(),
        script.display()
    );
    program(&bin, "node", &node);
    program(&bin, "npm", "exit 1");
    if let Some(version) = your_agent {
        program(&bin, "acme", &format!("echo 'acme {version}'"));
    }
    let checksum: String = Sha256::digest(TARBALL)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let profile = format!(
        "name: acme\nshown_name: Acme Agent\nstart:\n    adapter: \"@acme/agent-acp\"\n    version: 1.2.3\n    sha256: {checksum}\n    own_program: {{ command: acme, env: ACME_PATH, oldest_version: 2.0.0 }}\n    megabytes: {{ alone: 56, with_agent: 381 }}\n"
    );
    fs::write(home.path().join("agents/acme.yaml"), profile).unwrap();
    let (answer, answers) = channel();
    let npm = Arc::new(Npm {
        answers: Mutex::new(answers),
        installed: Mutex::default(),
    });
    let installer = Arc::clone(&npm);
    let path = bin.clone().into_os_string();
    let takod = TestTakod::start_in(home, move |config| {
        config.shipped_agents = Vec::new();
        config.agent_env.launch_path = path;
        config.installer = installer;
    });
    let repo = repo_with_readme("# sync-service\n");
    Mac {
        arms: Arms::open(takod, &[repo.path()]),
        npm,
        answer,
        bin,
        _repo: repo,
    }
}

impl Mac {
    fn send_the_first_message(&self) -> ArmId {
        self.arms.start("acme", PROMPT)
    }

    fn until_npm_runs(&self) -> AgentFetching {
        let fetching = self.arms.next(method::AGENT_FETCHING);
        serde_json::from_value(fetching.params.unwrap()).unwrap()
    }

    fn answers_the_message(&self, arm: &ArmId) {
        let ended: ArmTurnEnded = self.arms.next_of(method::ARM_TURN_ENDED, arm);
        assert_eq!(ended.stop_reason, "end_turn");
    }
}

#[test]
fn the_first_message_fetches_only_the_adapter_and_runs_your_agent() {
    let mac = mac_with(Some("2.1.0"));
    let arm = mac.send_the_first_message();
    let fetching = mac.until_npm_runs();
    assert_eq!(fetching.agent, "acme");
    assert!(fetching.bytes > 0);
    assert_eq!(fetching.total_bytes, Some(56_000_000));
    let waiting = listed_arm(&mac.arms, &arm);
    assert!(waiting.waits_for_fetch);
    assert_eq!(waiting.state, ArmState::Running);
    let history = mac.arms.app.arm_history(&arm).unwrap();
    assert_eq!(history.updates[0]["content"]["text"], PROMPT);
    mac.answer.send(Ok(())).unwrap();
    mac.answers_the_message(&arm);
    assert!(!listed_arm(&mac.arms, &arm).waits_for_fetch);
    assert_eq!(*mac.npm.installed.lock().unwrap(), [Contents::AdapterAlone]);
    assert_eq!(
        fs::read_to_string(mac.bin.join("handed-over")).unwrap(),
        mac.bin.join("acme").display().to_string()
    );
}

#[test]
fn the_second_arm_starts_with_no_fetch() {
    let mac = mac_with(Some("2.1.0"));
    mac.answer.send(Ok(())).unwrap();
    let first = mac.send_the_first_message();
    mac.answers_the_message(&first);
    let second = mac.send_the_first_message();
    mac.answers_the_message(&second);
    assert_eq!(mac.npm.installed.lock().unwrap().len(), 1);
}

#[test]
fn two_first_messages_share_one_fetch() {
    let mac = mac_with(Some("2.1.0"));
    let arms = [mac.send_the_first_message(), mac.send_the_first_message()];
    mac.until_npm_runs();
    mac.answer.send(Ok(())).unwrap();
    let ended: Vec<ArmTurnEnded> = mac
        .arms
        .each_of(method::ARM_TURN_ENDED, &[&arms[0], &arms[1]]);
    assert_eq!(ended.len(), 2);
    assert_eq!(mac.npm.installed.lock().unwrap().len(), 1);
}

#[test]
fn a_failed_fetch_says_why_and_try_again_sends_your_message() {
    let mac = mac_with(Some("2.1.0"));
    mac.answer
        .send(Err(InstallError {
            problem: "npm failed:".to_string(),
            output: "npm error code ENOTFOUND".to_string(),
        }))
        .unwrap();
    let arm = mac.send_the_first_message();
    let failed: ArmFailed = mac.arms.next_of(method::ARM_FAILED, &arm);
    assert_eq!(failed.code, code::AGENT_NOT_READY);
    assert_eq!(failed.message, "npm gave no answer. Check your network.");
    assert_eq!(
        failed.stderr,
        "Couldn't fetch agent-acp 1.2.3. npm failed: npm error code ENOTFOUND"
    );
    assert!(!listed_arm(&mac.arms, &arm).waits_for_fetch);
    mac.answer.send(Ok(())).unwrap();
    mac.arms.app.start_arm_again(&arm).unwrap();
    mac.answers_the_message(&arm);
}

fn refused(mac: &Mac) -> AgentNotReadyData {
    let params = mac.arms.params(None, "acme", PROMPT);
    let error = rpc_error(mac.arms.app.start_arm(&params));
    assert_eq!(error.code, code::AGENT_NOT_READY);
    error.data_as().unwrap()
}

#[test]
fn with_no_agent_tako_downloads_nothing_until_you_ask() {
    let mac = mac_with(None);
    let not_ready = refused(&mac);
    assert_eq!(not_ready.state, AgentState::NotInstalled);
    assert_eq!(not_ready.reason, "acme isn't on your PATH.");
    assert!(mac.npm.installed.lock().unwrap().is_empty());
    mac.answer.send(Ok(())).unwrap();
    mac.arms.app.fetch_agent("acme").unwrap();
    mac.arms.next_where(|notification| {
        notification.method == method::AGENT_CHANGED
            && notification.params.as_ref().unwrap()["state"] == "ready"
    });
    assert_eq!(*mac.npm.installed.lock().unwrap(), [Contents::WithAgent]);
    let arm = mac.send_the_first_message();
    mac.answers_the_message(&arm);
}

#[test]
fn an_agent_that_is_too_old_says_both_versions() {
    let mac = mac_with(Some("1.9.0"));
    let not_ready = refused(&mac);
    assert_eq!(not_ready.state, AgentState::TooOld);
    assert_eq!(
        not_ready.reason,
        "You have v1.9.0, and tako needs v2.0.0 or newer."
    );
}

#[test]
fn you_can_stop_an_arm_that_waits_for_its_agent() {
    let mac = mac_with(Some("2.1.0"));
    let arm = mac.send_the_first_message();
    mac.until_npm_runs();
    mac.arms.app.stop_arm(&arm).unwrap();
    let _: ArmParams = mac.arms.next_of(method::ARM_STOPPED, &arm);
    let stopped = listed_arm(&mac.arms, &arm);
    assert_eq!(stopped.state, ArmState::Stopped);
    assert!(!stopped.waits_for_fetch);
    mac.answer.send(Ok(())).unwrap();
}

#[test]
fn an_arm_that_waits_refuses_a_terminal() {
    let mac = mac_with(Some("2.1.0"));
    let arm = mac.send_the_first_message();
    mac.until_npm_runs();
    assert!(mac.arms.app.attach_arm(&arm).is_err());
    mac.answer.send(Ok(())).unwrap();
    mac.answers_the_message(&arm);
}
