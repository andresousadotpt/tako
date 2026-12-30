use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tako_integration::arms::Arms;
use tako_integration::git::repo_with_readme;
use tako_integration::one_agent::{NEW, TURN};
use tako_integration::{TestTakod, next_notification_named};
use tako_protocol::agent::{Agent, AgentCopy, AgentSource, AgentState};
use tako_protocol::agent_catalog::{AgentCatalogChanged, CatalogAgent, CatalogGroup, CatalogState};
use tako_protocol::arm::{ArmParams, ArmTurnEnded};
use tako_protocol::types::ClientKind;
use tako_protocol::{CallError, Client, code, method};
use tako_testkit::TempHome;
use takod::agents::acp_registry::REGISTRY_URL;
use takod::agents::adapter::Contents;
use takod::agents::installer::{InstallError, Installer, Job, LockState};
use takod::agents::shipped::{ShippedFile, ShippedProfile};

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");
const FROM_NPM: &str = "https://registry.npmjs.org/acme/-/acme-1.0.0.tgz";
const NOT_PUBLISHED: &str = "The download isn't what its maker published. tako deleted it.";

type Install = Result<(), InstallError>;

#[derive(Debug, Default)]
struct Internet {
    files: Mutex<BTreeMap<String, Vec<u8>>>,
    lock: Mutex<String>,
    is_down: AtomicBool,
    is_slow: AtomicBool,
}

fn no_answer() -> InstallError {
    InstallError {
        problem: "curl failed:".to_string(),
        output: "curl: (6) Could not resolve host".to_string(),
    }
}

impl Internet {
    fn publish(&self, url: &str, bytes: Vec<u8>) {
        self.files.lock().unwrap().insert(url.to_string(), bytes);
    }

    fn file(&self, url: &str) -> Result<Vec<u8>, InstallError> {
        let files = self.files.lock().unwrap();
        let found = files.get(url).cloned();
        found
            .filter(|_| !self.is_down.load(Ordering::Relaxed))
            .ok_or_else(no_answer)
    }
}

impl Installer for Internet {
    fn read(&self, url: &str, _job: &Job) -> Result<String, InstallError> {
        self.file(url)
            .map(|bytes| String::from_utf8(bytes).unwrap())
    }

    fn size(&self, url: &str, _job: &Job) -> Option<u64> {
        self.file(url).ok().map(|bytes| bytes.len() as u64)
    }

    fn download(&self, url: &str, to: &Path, job: &Job) -> Install {
        while self.is_slow.load(Ordering::Relaxed) {
            if job.switch.is_stopped() {
                return Err(InstallError::from("stopped".to_string()));
            }
            thread::sleep(Duration::from_millis(5));
        }
        fs::write(to, self.file(url)?).map_err(|error| error.to_string().into())
    }

    fn make_lock(&self, folder: &Path, _job: &Job) -> Install {
        let lock = self.lock.lock().unwrap().clone();
        fs::write(folder.join("package-lock.json"), lock).map_err(|error| error.to_string().into())
    }

    fn install(&self, folder: &Path, _: LockState, _: Contents, _: &Job) -> Install {
        let package = folder.join("node_modules/acme");
        fs::create_dir_all(&package).unwrap();
        fs::write(package.join("index.js"), "run()\n").unwrap();
        fs::write(package.join("package.json"), r#"{"bin": "index.js"}"#).unwrap();
        Ok(())
    }
}

fn sha256(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn program(path: &Path, body: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

fn archive_of_the_fake_agent(script: &Path) -> Vec<u8> {
    let folder = tempfile::tempdir().unwrap();
    let body = format!("exec '{FAKE_AGENT}' '{}'", script.display());
    program(&folder.path().join("files/goose"), &body);
    let archive = folder.path().join("made.tar.gz");
    let packed = Command::new("/usr/bin/tar")
        .arg("-czf")
        .arg(&archive)
        .arg("-C")
        .arg(folder.path().join("files"))
        .arg(".")
        .status();
    assert!(packed.unwrap().success());
    fs::read(archive).unwrap()
}

fn entry(id: &str, version: &str, distribution: &Value) -> Value {
    json!({
        "id": id,
        "name": id,
        "version": version,
        "authors": ["Block"],
        "license": "Apache-2.0",
        "website": "https://example.com/agent",
        "distribution": distribution,
    })
}

fn archive_url(version: &str) -> String {
    format!("https://example.com/goose-{version}.tar.gz")
}

struct Mac {
    internet: Arc<Internet>,
    home: Arc<TempHome>,
    archive: Vec<u8>,
}

impl Mac {
    fn new() -> Mac {
        let home = Arc::new(TempHome::new());
        let script = home.path().join("script.yaml");
        fs::write(
            &script,
            format!("steps:\n    - expect: initialize\n{NEW}{TURN}"),
        )
        .unwrap();
        let mac = Mac {
            internet: Arc::default(),
            archive: archive_of_the_fake_agent(&script),
            home,
        };
        mac.list_goose("1.0.0");
        mac
    }

    fn goose(&self, version: &str) -> Value {
        let url = archive_url(version);
        self.internet.publish(&url, self.archive.clone());
        let program = json!({"archive": url, "cmd": "./goose", "sha256": sha256(&self.archive), "args": ["acp"]});
        entry(
            "goose",
            version,
            &json!({"binary": {"darwin-aarch64": program}}),
        )
    }

    fn list_goose(&self, version: &str) {
        self.list(&[self.goose(version)]);
    }

    fn list(&self, agents: &[Value]) {
        let registry = json!({"version": "1.0.0", "agents": agents, "extensions": []});
        self.internet
            .publish(REGISTRY_URL, registry.to_string().into_bytes());
    }

    fn start(&self) -> TestTakod {
        self.start_with(Vec::new())
    }

    fn start_with(&self, shipped: Vec<ShippedProfile>) -> TestTakod {
        let internet = Arc::clone(&self.internet);
        let bin = self.home.path().join("bin").into_os_string();
        TestTakod::start_shared(Arc::clone(&self.home), move |config| {
            config.shipped_agents = shipped;
            config.agent_env.launch_path = bin;
            config.installer = internet;
        })
    }

    fn has_a_folder(&self, name: &str) -> bool {
        self.home
            .path()
            .join("installed-agents")
            .join(name)
            .exists()
    }
}

fn shipped(name: &'static str, text: &str) -> ShippedProfile {
    ShippedProfile {
        profile: ShippedFile {
            name,
            text: Box::leak(text.to_string().into_boxed_str()),
        },
        lock: None,
    }
}

fn in_the_catalog(app: &Client, name: &str) -> CatalogAgent {
    let agents = app.agent_catalog().unwrap().agents;
    agents
        .into_iter()
        .find(|agent| agent.name == name)
        .unwrap_or_else(|| panic!("the catalog has no {name}"))
}

fn catalog_changed_to(app: &Client, name: &str, state: CatalogState) -> CatalogAgent {
    loop {
        let changed = next_notification_named(app, method::AGENT_CATALOG_CHANGED);
        let changed: AgentCatalogChanged = serde_json::from_value(changed.params.unwrap()).unwrap();
        let found = changed
            .agents
            .into_iter()
            .find(|agent| agent.name == name && agent.state == state);
        if let Some(agent) = found {
            return agent;
        }
    }
}

fn install(app: &Client, name: &str) {
    app.agent_catalog().unwrap();
    app.fetch_agent(name).unwrap();
    catalog_changed_to(app, name, CatalogState::Installed);
}

fn listed(app: &Client, name: &str) -> Option<Agent> {
    let agents = app.list_agents().unwrap().agents;
    agents.into_iter().find(|agent| agent.name == name)
}

#[test]
fn the_catalog_lists_tested_agents_then_the_registry() {
    let mac = Mac::new();
    let unchecked = json!({"binary": {"darwin-aarch64": {"archive": "https://example.com/c.zip", "cmd": "./cursor"}}});
    let tested_one = json!({"npx": {"package": "acme-acp@9.9.9"}});
    mac.list(&[
        mac.goose("1.0.0"),
        entry("cursor", "3.0.0", &unchecked),
        entry("acme-acp", "9.9.9", &tested_one),
    ]);
    let profile = "name: acme\nshown_name: Acme\nabout:\n    maker: Acme Inc\n    license: MIT\n    page: https://example.com/acme\n    registry: [acme-acp]\nstart:\n    command: acme\n    version: 1.0.0\n    takos_copy:\n        url: https://example.com/acme.zip\n        sha256: 0000000000000000000000000000000000000000000000000000000000000000\n        program: acme\n        megabytes: 74\n";
    let takod = mac.start_with(vec![shipped("acme.yaml", profile)]);
    let app = takod.connect_as(ClientKind::App);
    let catalog = app.agent_catalog().unwrap();
    assert!(!catalog.is_offline);
    assert!(catalog.read_at.is_some());
    let rows: Vec<_> = catalog
        .agents
        .iter()
        .map(|agent| (agent.name.as_str(), agent.group, agent.state))
        .collect();
    assert_eq!(
        rows,
        [
            ("acme", CatalogGroup::Tested, CatalogState::CanInstall),
            ("cursor", CatalogGroup::More, CatalogState::CantInstall),
            ("goose", CatalogGroup::More, CatalogState::CanInstall),
        ]
    );
    assert_eq!(catalog.agents[0].bytes, Some(74_000_000));
    assert_eq!(
        catalog.agents[1].reason.as_deref(),
        Some("No checksum: tako can't check it")
    );
    let sized = catalog_changed_to(&app, "goose", CatalogState::CanInstall);
    assert_eq!(sized.bytes, Some(mac.archive.len() as u64));
}

#[test]
fn offline_the_list_is_the_last_one_even_after_a_restart() {
    let mac = Mac::new();
    let takod = mac.start();
    let first = takod.connect_as(ClientKind::App).agent_catalog().unwrap();
    drop(takod);
    mac.internet.is_down.store(true, Ordering::Relaxed);
    let takod = mac.start();
    let app = takod.connect_as(ClientKind::App);
    let last = app.agent_catalog().unwrap();
    assert!(last.is_offline);
    assert_eq!(last.read_at, first.read_at);
    assert_eq!(last.agents[0].name, "goose");
    app.fetch_agent("goose").unwrap();
    let failed = catalog_changed_to(&app, "goose", CatalogState::Failed);
    assert_eq!(
        failed.reason.as_deref(),
        Some("example.com gave no answer. Check your network.")
    );
}

#[test]
fn an_installed_agent_answers_a_message_and_goes_when_you_remove_it() {
    let mac = Mac::new();
    let takod = mac.start();
    let app = takod.connect_as(ClientKind::App);
    install(&app, "goose");
    let goose = listed(&app, "goose").unwrap();
    assert_eq!(goose.source, AgentSource::Installed);
    assert_eq!(goose.state, AgentState::Ready);
    assert_eq!(goose.copy, Some(AgentCopy::Takos));
    assert_eq!(goose.version.as_deref(), Some("1.0.0"));
    let repo = repo_with_readme("# sync-service\n");
    let arms = Arms::open(takod, &[repo.path()]);
    let arm = arms.start("goose", "Add retry to the sync client.");
    let ended: ArmTurnEnded = arms.next_of(method::ARM_TURN_ENDED, &arm);
    assert_eq!(ended.stop_reason, "end_turn");
    assert_eq!(app.arms_on_agent("goose").unwrap().arms, 1);
    app.remove_agent("goose").unwrap();
    let _: ArmParams = arms.next_of(method::ARM_STOPPED, &arm);
    assert_eq!(listed(&app, "goose"), None);
    assert!(!mac.has_a_folder("goose@1.0.0"));
    assert!(!mac.has_a_folder("goose.json"));
    assert_eq!(
        in_the_catalog(&app, "goose").state,
        CatalogState::CanInstall
    );
}

#[test]
fn an_installed_agent_is_still_there_after_a_restart() {
    let mac = Mac::new();
    let takod = mac.start();
    install(&takod.connect_as(ClientKind::App), "goose");
    drop(takod);
    let takod = mac.start();
    let goose = listed(&takod.connect_as(ClientKind::App), "goose").unwrap();
    assert_eq!(goose.state, AgentState::Ready);
}

#[test]
fn a_download_that_changed_never_runs() {
    let mac = Mac::new();
    let takod = mac.start();
    let app = takod.connect_as(ClientKind::App);
    app.agent_catalog().unwrap();
    mac.internet
        .publish(&archive_url("1.0.0"), b"something else".to_vec());
    app.fetch_agent("goose").unwrap();
    let failed = catalog_changed_to(&app, "goose", CatalogState::Failed);
    assert_eq!(failed.reason.as_deref(), Some(NOT_PUBLISHED));
    assert!(!mac.has_a_folder("goose@1.0.0"));
    assert_eq!(listed(&app, "goose"), None);
}

#[test]
fn an_update_waits_for_you() {
    let mac = Mac::new();
    let takod = mac.start();
    let app = takod.connect_as(ClientKind::App);
    install(&app, "goose");
    mac.list_goose("1.1.0");
    app.agent_catalog().unwrap();
    let goose = listed(&app, "goose").unwrap();
    assert_eq!(goose.version.as_deref(), Some("1.0.0"));
    assert_eq!(goose.update.as_deref(), Some("1.1.0"));
    install(&app, "goose");
    let goose = listed(&app, "goose").unwrap();
    assert_eq!(goose.version.as_deref(), Some("1.1.0"));
    assert_eq!(goose.update, None);
    assert!(!mac.has_a_folder("goose@1.0.0"));
}

#[test]
fn a_canceled_install_leaves_nothing_and_no_error() {
    let mac = Mac::new();
    mac.internet.is_slow.store(true, Ordering::Relaxed);
    let takod = mac.start();
    let app = takod.connect_as(ClientKind::App);
    app.agent_catalog().unwrap();
    app.fetch_agent("goose").unwrap();
    catalog_changed_to(&app, "goose", CatalogState::Installing);
    app.stop_fetch("goose").unwrap();
    let goose = catalog_changed_to(&app, "goose", CatalogState::CanInstall);
    assert_eq!(goose.reason, None);
    assert!(!mac.has_a_folder("goose@1.0.0"));
    assert!(!mac.has_a_folder("goose@1.0.0.partial"));
}

fn npm_lock(dependency: &str, integrity: &str) -> String {
    let packages = json!({
        "": {},
        "node_modules/acme": {"version": "1.0.0", "resolved": FROM_NPM, "integrity": "sha512-abc"},
        "node_modules/dep": {"version": "2.0.0", "resolved": dependency, "integrity": integrity},
    });
    json!({"lockfileVersion": 3, "packages": packages}).to_string()
}

#[test]
fn an_npm_agent_installs_only_when_npm_has_every_checksum() {
    let mac = Mac::new();
    let from_npm = json!({"npx": {"package": "acme@1.0.0", "args": ["--acp"]}});
    mac.list(&[entry("acme", "1.0.0", &from_npm)]);
    for name in ["node", "npm"] {
        program(&mac.home.path().join("bin").join(name), "echo v24.0.0");
    }
    let takod = mac.start();
    let app = takod.connect_as(ClientKind::App);
    app.agent_catalog().unwrap();
    *mac.internet.lock.lock().unwrap() = npm_lock("git+ssh://git@example.com/dep.git", "");
    app.fetch_agent("acme").unwrap();
    let failed = catalog_changed_to(&app, "acme", CatalogState::Failed);
    assert_eq!(
        failed.reason.as_deref(),
        Some("tako can't check every part of it, so it didn't install it.")
    );
    *mac.internet.lock.lock().unwrap() = npm_lock(FROM_NPM, "sha512-def");
    app.fetch_agent("acme").unwrap();
    catalog_changed_to(&app, "acme", CatalogState::Installed);
    assert_eq!(listed(&app, "acme").unwrap().state, AgentState::Ready);
}

#[test]
fn with_an_old_node_tako_fetches_its_own_and_checks_it() {
    let mac = Mac::new();
    let from_npm = json!({"npx": {"package": "acme@1.0.0"}});
    mac.list(&[entry("acme", "1.0.0", &from_npm)]);
    program(&mac.home.path().join("bin/node"), "echo v18.0.0");
    let node = takod::agents::node::pinned();
    mac.internet.publish(&node.url, b"not Node".to_vec());
    let takod = mac.start();
    let app = takod.connect_as(ClientKind::App);
    app.agent_catalog().unwrap();
    app.fetch_agent("acme").unwrap();
    let failed = catalog_changed_to(&app, "acme", CatalogState::Failed);
    assert_eq!(failed.reason.as_deref(), Some(NOT_PUBLISHED));
    assert!(!takod::agents::node::folder(mac.home.path()).exists());
}

#[test]
fn an_agent_with_no_checksum_is_refused() {
    let mac = Mac::new();
    let unchecked = json!({"binary": {"darwin-aarch64": {"archive": "https://example.com/c.zip", "cmd": "./cursor"}}});
    mac.list(&[entry("cursor", "3.0.0", &unchecked)]);
    let takod = mac.start();
    let app = takod.connect_as(ClientKind::App);
    app.agent_catalog().unwrap();
    match app.fetch_agent("cursor") {
        Err(CallError::Rpc(error)) => assert_eq!(error.code, code::AGENT_NOT_READY),
        other => panic!("expected a refusal, got {other:?}"),
    }
}
