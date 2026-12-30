use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::Arc;

use sha2::{Digest, Sha256};
use tako_integration::no_downloads::NoDownloads;
use tako_integration::{TestTakod, next_notification_named};
use tako_protocol::agent::{Agent, AgentSource, AgentState};
use tako_protocol::types::ClientKind;
use tako_protocol::{CallError, Client, code, method};
use tako_testkit::TempHome;
use tako_testkit::fake_agent::{FakeAgentProfile, script_path};
use takod::agents::adapter::Contents;
use takod::agents::env::PATH_MARK;
use takod::agents::installer::{InstallError, Installer, Job, LockState};

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");
const TARBALL: &[u8] = b"a tarball fixture";

#[derive(Debug)]
struct FixtureInstaller {
    tarball: &'static [u8],
}

impl Installer for FixtureInstaller {
    fn read(&self, url: &str, job: &Job) -> Result<String, InstallError> {
        NoDownloads.read(url, job)
    }

    fn size(&self, _url: &str, _job: &Job) -> Option<u64> {
        None
    }

    fn make_lock(&self, folder: &Path, job: &Job) -> Result<(), InstallError> {
        NoDownloads.make_lock(folder, job)
    }

    fn download(&self, _url: &str, to: &Path, _job: &Job) -> Result<(), InstallError> {
        fs::write(to, self.tarball).map_err(|error| error.to_string().into())
    }

    fn install(
        &self,
        folder: &Path,
        _lock: LockState,
        _contents: Contents,
        _job: &Job,
    ) -> Result<(), InstallError> {
        let package = folder.join("node_modules/@acme/agent-acp");
        fs::create_dir_all(package.join("dist")).map_err(|error| error.to_string())?;
        fs::write(package.join("dist/index.js"), "run()\n")
            .map_err(|error| error.to_string().into())
    }
}

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn write_profile(home: &Path, file: &str, text: &str) {
    fs::create_dir_all(home.join("agents")).unwrap();
    fs::write(home.join("agents").join(file), text).unwrap();
}

fn node_and_npm(home: &Path) -> std::ffi::OsString {
    let bin = home.join("bin");
    fs::create_dir_all(&bin).unwrap();
    for program in ["node", "npm"] {
        let path = bin.join(program);
        fs::write(&path, "#!/bin/sh\n").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    bin.into_os_string()
}

fn start_with_adapter(tarball: &'static [u8]) -> TestTakod {
    let home = TempHome::new();
    let profile = format!(
        "name: acme\nstart:\n    adapter: \"@acme/agent-acp\"\n    version: 1.2.3\n    sha256: {}\n",
        sha256(TARBALL)
    );
    write_profile(home.path(), "acme.yaml", &profile);
    let path = node_and_npm(home.path());
    TestTakod::start_in(home, move |config| {
        config.shipped_agents = Vec::new();
        config.agent_env.launch_path = path;
        config.installer = Arc::new(FixtureInstaller { tarball });
    })
}

fn agents(client: &Client) -> Vec<Agent> {
    client.list_agents().expect("agent.list failed").agents
}

fn agent(client: &Client, name: &str) -> Agent {
    agents(client)
        .into_iter()
        .find(|agent| agent.name == name)
        .unwrap_or_else(|| panic!("agent.list has no {name}"))
}

fn changed(client: &Client) -> Agent {
    let notification = next_notification_named(client, method::AGENT_CHANGED);
    serde_json::from_value(notification.params.unwrap()).unwrap()
}

fn changed_until(client: &Client, state: AgentState) -> Agent {
    loop {
        let agent = changed(client);
        if agent.state == state {
            return agent;
        }
    }
}

#[test]
fn lists_every_shipped_profile() {
    let takod = TestTakod::start();
    let client = takod.connect_as(ClientKind::Test);
    for (name, modes) in [("claude-code", 5), ("codex", 5), ("opencode", 4)] {
        let agent = agent(&client, name);
        assert_eq!(agent.source, AgentSource::Shipped);
        assert_eq!(agent.modes.len(), modes, "{name}");
    }
}

#[test]
fn your_profile_wins_over_a_shipped_one() {
    let home = TempHome::new();
    FakeAgentProfile::write(
        home.path(),
        Path::new(FAKE_AGENT),
        &script_path("every-step.yaml"),
    )
    .unwrap();
    let fake = fs::read_to_string(home.path().join("agents/fake.yaml")).unwrap();
    write_profile(
        home.path(),
        "fake.yaml",
        &fake.replace("name: fake", "name: codex"),
    );
    let takod = TestTakod::start_in(home, |_| {});
    let codex = agent(&takod.connect_as(ClientKind::Test), "codex");
    assert_eq!(codex.source, AgentSource::Yours);
    assert_eq!(codex.state, AgentState::Ready);
}

#[test]
fn the_fake_agent_profile_is_ready() {
    let home = TempHome::new();
    FakeAgentProfile::write(
        home.path(),
        Path::new(FAKE_AGENT),
        &script_path("every-step.yaml"),
    )
    .unwrap();
    let takod = TestTakod::start_in(home, |_| {});
    let fake = agent(&takod.connect_as(ClientKind::Test), "fake");
    assert_eq!(fake.source, AgentSource::Yours);
    assert_eq!(fake.state, AgentState::Ready);
}

#[test]
fn a_broken_profile_shows_its_line() {
    let home = TempHome::new();
    write_profile(home.path(), "bad.yaml", "name: bad\nstart: [\n");
    let takod = TestTakod::start_in(home, |_| {});
    let bad = agent(&takod.connect_as(ClientKind::Test), "bad");
    assert_eq!(bad.state, AgentState::Broken);
    assert!(bad.reason.unwrap().starts_with("bad.yaml, line"));
}

#[test]
fn a_new_profile_works_with_no_restart() {
    let takod = TestTakod::start();
    let app = takod.connect_as(ClientKind::App);
    FakeAgentProfile::write(
        takod.home(),
        Path::new(FAKE_AGENT),
        &script_path("every-step.yaml"),
    )
    .unwrap();
    let fake = changed(&app);
    assert_eq!(fake.name, "fake");
    assert_eq!(fake.state, AgentState::Ready);
}

#[test]
fn an_adapter_needs_a_fetch_first() {
    let takod = start_with_adapter(TARBALL);
    let acme = agent(&takod.connect_as(ClientKind::Test), "acme");
    assert_eq!(acme.state, AgentState::NeedsFetch);
    assert_eq!(acme.version.as_deref(), Some("1.2.3"));
}

#[test]
fn a_fetch_installs_the_adapter() {
    let takod = start_with_adapter(TARBALL);
    let app = takod.connect_as(ClientKind::App);
    app.fetch_agent("acme").unwrap();
    assert_eq!(changed(&app).state, AgentState::Fetching);
    changed_until(&app, AgentState::Ready);
    assert!(
        takod
            .home()
            .join("adapters/@acme/agent-acp@1.2.3/.tako-manifest.json")
            .is_file()
    );
    assert_eq!(agent(&app, "acme").state, AgentState::Ready);
}

#[test]
fn a_tarball_with_the_wrong_checksum_is_refused() {
    let takod = start_with_adapter(b"a changed tarball");
    let app = takod.connect_as(ClientKind::App);
    app.fetch_agent("acme").unwrap();
    let acme = changed_until(&app, AgentState::NeedsFetch);
    assert_eq!(
        acme.reason.as_deref(),
        Some("The download isn't what its maker published. tako deleted it.")
    );
    assert_eq!(
        acme.details.as_deref(),
        Some("The download of agent-acp 1.2.3 doesn't match its checksum.")
    );
    assert!(!takod.home().join("adapters/@acme/agent-acp@1.2.3").exists());
}

#[test]
fn a_fetch_of_an_unknown_agent_is_not_found() {
    let takod = TestTakod::start();
    let client = takod.connect_as(ClientKind::Test);
    match client.fetch_agent("nobody") {
        Err(CallError::Rpc(error)) => assert_eq!(error.code, code::NOT_FOUND),
        other => panic!("expected not found, got {other:?}"),
    }
}

fn program(path: &Path, body: &str) {
    fs::write(path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn an_agent_is_ready_once_your_shell_gives_its_path() {
    let home = TempHome::new();
    write_profile(
        home.path(),
        "acme.yaml",
        "name: acme\nshown_name: Acme Agent\nstart:\n    command: acme-agent\n",
    );
    let your_folder = tempfile::tempdir().unwrap();
    let shell = your_folder.path().join("login-shell");
    program(&shell, "exit 1");
    program(&your_folder.path().join("acme-agent"), "echo 1.0");
    let login_shell = shell.clone();
    let takod = TestTakod::start_in(home, move |config| {
        config.shipped_agents = Vec::new();
        config.agent_env.shell = Some(login_shell);
    });
    let client = takod.connect_as(ClientKind::App);
    let missing = agent(&client, "acme");
    assert_eq!(missing.state, AgentState::NotInstalled);
    assert_eq!(
        missing.reason.as_deref(),
        Some("tako can't find Acme Agent: it couldn't read your shell's PATH")
    );
    program(
        &shell,
        &format!("echo '{PATH_MARK}{}'", your_folder.path().display()),
    );
    agents(&client);
    assert_eq!(changed_until(&client, AgentState::Ready).name, "acme");
}
