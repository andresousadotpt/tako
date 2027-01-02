use std::cell::{Cell, RefCell};
use std::ffi::OsString;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;

use serde_json::json;
use tako::{Cli, EXIT_FAILED, EXIT_MISMATCH, EXIT_OK, NO_APP};
use tako_integration::{TestTakod, next_request};
use tako_protocol::home;
use tako_protocol::notifier::{About, AppShowParams};
use tako_protocol::types::{ClientKind, MismatchData, SessionId, StopReason};
use tako_protocol::{
    Client, LaunchError, Launcher, Message, Outcome, PROTOCOL, Response, RpcError, VERSION,
};
use tako_testkit::TempHome;

struct Printed {
    code: u8,
    output: String,
    errors: String,
}

fn tako(home: &Path, launcher: Option<&dyn Launcher>, args: &[&str]) -> Printed {
    tako_in(home, home, launcher, args)
}

fn tako_in(
    home: &Path,
    current_folder: &Path,
    launcher: Option<&dyn Launcher>,
    args: &[&str],
) -> Printed {
    let mut input: &[u8] = b"";
    let mut output = Vec::new();
    let mut errors = Vec::new();
    let mut cli = Cli {
        home: home.to_path_buf(),
        current_folder: current_folder.to_path_buf(),
        logs_folder: None,
        launcher,
        input: &mut input,
        output: &mut output,
        errors: &mut errors,
    };
    let code = tako::run(&mut cli, args.iter().map(OsString::from).collect());
    Printed {
        code,
        output: String::from_utf8(output).unwrap(),
        errors: String::from_utf8(errors).unwrap(),
    }
}

struct FakeLaunchd {
    home: Arc<TempHome>,
    registered: bool,
    started: RefCell<Vec<TestTakod>>,
    app_opens: Cell<u32>,
}

impl FakeLaunchd {
    fn new(home: Arc<TempHome>) -> FakeLaunchd {
        FakeLaunchd {
            home,
            registered: true,
            started: RefCell::new(Vec::new()),
            app_opens: Cell::new(0),
        }
    }

    fn unregistered(home: Arc<TempHome>) -> FakeLaunchd {
        FakeLaunchd {
            registered: false,
            ..FakeLaunchd::new(home)
        }
    }

    fn start(&self) {
        let takod = TestTakod::start_shared(Arc::clone(&self.home), |_| {});
        self.started.borrow_mut().push(takod);
    }

    fn starts(&self) -> usize {
        self.started.borrow().len()
    }
}

impl Launcher for FakeLaunchd {
    fn start_takod(&self) -> Result<(), LaunchError> {
        if !self.registered {
            return Err(LaunchError::NotRegistered);
        }
        self.start();
        Ok(())
    }

    fn open_app(&self) -> Result<(), LaunchError> {
        self.app_opens.set(self.app_opens.get() + 1);
        if !self.registered && self.starts() == 0 {
            self.start();
        }
        Ok(())
    }
}

struct MissingApp;

impl Launcher for MissingApp {
    fn start_takod(&self) -> Result<(), LaunchError> {
        Err(LaunchError::NotRegistered)
    }

    fn open_app(&self) -> Result<(), LaunchError> {
        Err(LaunchError::Failed(
            "no app with that bundle ID".to_string(),
        ))
    }
}

fn answer_show(app: Client) -> thread::JoinHandle<SessionId> {
    thread::spawn(move || {
        let request = next_request(&app);
        app.respond(request.id, Outcome::Success(json!({})))
            .unwrap();
        let shown: AppShowParams = serde_json::from_value(request.params.unwrap()).unwrap();
        let About::Session(session) = shown.about else {
            panic!("{shown:?}");
        };
        session
    })
}

fn old_takod(home: &Path) -> thread::JoinHandle<()> {
    let listener = UnixListener::bind(home::socket_path(home)).unwrap();
    thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let Ok(Message::Request(hello)) = Message::parse(line.as_bytes()) else {
            panic!("the CLI didn't start with a request");
        };
        let mismatch = RpcError::protocol_mismatch(PROTOCOL, old_takod_data());
        let reply = Response {
            jsonrpc: Default::default(),
            id: Some(hello.id),
            outcome: Outcome::Failure(mismatch),
        };
        let mut writer = stream;
        let mut framed = serde_json::to_vec(&reply).unwrap();
        framed.push(b'\n');
        writer.write_all(&framed).unwrap();
    })
}

fn old_takod_data() -> MismatchData {
    MismatchData {
        takod_protocol: PROTOCOL - 1,
        takod_version: "0.0.9".to_string(),
        arms: 0,
        bots: 0,
        shells: 0,
    }
}

fn session_folders(takod: &TestTakod) -> Vec<PathBuf> {
    let client = takod.connect_as(ClientKind::Test);
    let sessions = client.list_sessions().unwrap().sessions;
    sessions[0].folders.clone()
}

#[test]
fn a_folder_opens_in_the_app() {
    let takod = TestTakod::start();
    let shown = answer_show(takod.connect_as(ClientKind::App));
    let parent = tempfile::tempdir().unwrap();
    let folder = parent.path().join("api");
    fs::create_dir(&folder).unwrap();
    let printed = tako(takod.home(), None, &[folder.to_str().unwrap()]);
    assert_eq!(printed.code, EXIT_OK, "{}", printed.errors);
    assert_eq!(printed.output, "");
    let shown = shown.join().unwrap();
    assert_eq!(shown.0, "api");
    assert_eq!(
        session_folders(&takod),
        [fs::canonicalize(&folder).unwrap()]
    );
}

#[test]
fn no_folder_opens_a_session_in_a_scratch_folder() {
    let takod = TestTakod::start();
    let shown = answer_show(takod.connect_as(ClientKind::App));
    let printed = tako(takod.home(), None, &["--no-folder"]);
    assert_eq!(printed.code, EXIT_OK, "{}", printed.errors);
    let shown = shown.join().unwrap();
    let scratch = takod.home().join("scratch").join(&shown.0);
    assert!(scratch.is_dir());
    assert_eq!(session_folders(&takod), [scratch]);
}

#[test]
fn folders_are_made_absolute() {
    let takod = TestTakod::start();
    let parent = tempfile::tempdir().unwrap();
    fs::create_dir(parent.path().join("api")).unwrap();
    fs::create_dir(parent.path().join("web")).unwrap();
    let api = parent.path().join("api");
    let printed = tako_in(takod.home(), &api, None, &[".", "../web"]);
    assert_eq!(printed.code, EXIT_OK, "{}", printed.errors);
    let parent = fs::canonicalize(parent.path()).unwrap();
    assert_eq!(
        session_folders(&takod),
        [parent.join("api"), parent.join("web")]
    );
}

#[test]
fn a_missing_folder_is_a_clear_error() {
    let takod = TestTakod::start();
    let printed = tako(takod.home(), None, &["repos/apii"]);
    assert_eq!(printed.code, EXIT_FAILED);
    assert_eq!(printed.errors, "No folder at repos/apii.\n");
    let client = takod.connect_as(ClientKind::Test);
    assert!(client.list_sessions().unwrap().sessions.is_empty());
}

#[test]
fn with_no_app_and_no_launcher_it_says_so() {
    let takod = TestTakod::start();
    let folder = tempfile::tempdir().unwrap();
    let printed = tako(takod.home(), None, &[folder.path().to_str().unwrap()]);
    assert_eq!(printed.code, EXIT_OK);
    assert_eq!(printed.output, format!("{NO_APP}\n"));
}

#[test]
fn with_no_app_the_launcher_opens_it() {
    let home = Arc::new(TempHome::new());
    let _takod = TestTakod::start_shared(Arc::clone(&home), |_| {});
    let launchd = FakeLaunchd::new(Arc::clone(&home));
    let folder = tempfile::tempdir().unwrap();
    let printed = tako(
        home.path(),
        Some(&launchd),
        &[folder.path().to_str().unwrap()],
    );
    assert_eq!(printed.code, EXIT_OK, "{}", printed.errors);
    assert_eq!(printed.output, "");
    assert_eq!(launchd.app_opens.get(), 1);
    assert_eq!(launchd.starts(), 0);
}

#[test]
fn a_stopped_takod_is_started_then_opens_the_folder() {
    let home = Arc::new(TempHome::new());
    let launchd = FakeLaunchd::new(Arc::clone(&home));
    let folder = tempfile::tempdir().unwrap();
    let printed = tako(
        home.path(),
        Some(&launchd),
        &[folder.path().to_str().unwrap()],
    );
    assert_eq!(printed.code, EXIT_OK, "{}", printed.errors);
    assert_eq!(launchd.starts(), 1);
    assert_eq!(
        session_folders(&launchd.started.borrow()[0]),
        [fs::canonicalize(folder.path()).unwrap()]
    );
}

#[test]
fn an_unregistered_takod_opens_the_app_to_register_it() {
    let home = Arc::new(TempHome::new());
    let launchd = FakeLaunchd::unregistered(Arc::clone(&home));
    let folder = tempfile::tempdir().unwrap();
    let printed = tako(
        home.path(),
        Some(&launchd),
        &[folder.path().to_str().unwrap()],
    );
    assert_eq!(printed.code, EXIT_OK, "{}", printed.errors);
    assert_eq!(launchd.starts(), 1);
    assert!(launchd.app_opens.get() >= 1);
}

#[test]
fn a_missing_app_is_a_clear_error() {
    let home = TempHome::new();
    let folder = tempfile::tempdir().unwrap();
    let printed = tako(
        home.path(),
        Some(&MissingApp),
        &[folder.path().to_str().unwrap()],
    );
    assert_eq!(printed.code, EXIT_FAILED);
    assert_eq!(
        printed.errors,
        "takod isn't set up, and tako can't open the app to set it up: no app with that bundle ID. Install tako, then open it once.\n"
    );
}

#[test]
fn a_stopped_takod_with_no_launcher_is_a_clear_error() {
    let home = TempHome::new();
    let printed = tako(home.path(), None, &[]);
    assert_eq!(printed.code, EXIT_FAILED);
    assert!(printed.errors.starts_with("takod isn't running in "));
}

#[test]
fn a_mismatch_says_to_restart_with_code_2() {
    let home = TempHome::new();
    let old = old_takod(home.path());
    let printed = tako(home.path(), None, &[]);
    old.join().unwrap();
    assert_eq!(printed.code, EXIT_MISMATCH);
    assert_eq!(
        printed.errors,
        format!(
            "takod runs protocol {}, but this tako needs {PROTOCOL}. Run `tako restart`, or open tako.\n",
            PROTOCOL - 1
        )
    );
}

#[test]
fn version_prints_tako_and_takod() {
    let takod = TestTakod::start();
    let printed = tako(takod.home(), None, &["--version"]);
    assert_eq!(printed.code, EXIT_OK);
    assert_eq!(
        printed.output,
        format!("tako {VERSION} (protocol {PROTOCOL})\ntakod {VERSION} (protocol {PROTOCOL})\n")
    );
}

#[test]
fn version_never_starts_takod() {
    let home = Arc::new(TempHome::new());
    let launchd = FakeLaunchd::new(Arc::clone(&home));
    let printed = tako(home.path(), Some(&launchd), &["--version"]);
    assert_eq!(printed.code, EXIT_OK);
    assert_eq!(
        printed.output,
        format!("tako {VERSION} (protocol {PROTOCOL})\ntakod isn't running\n")
    );
    assert_eq!(launchd.starts(), 0);
}

#[test]
fn version_shows_an_old_takod() {
    let home = TempHome::new();
    let old = old_takod(home.path());
    let printed = tako(home.path(), None, &["-V"]);
    old.join().unwrap();
    assert_eq!(printed.code, EXIT_OK);
    assert!(
        printed
            .output
            .ends_with(&format!("takod 0.0.9 (protocol {})\n", PROTOCOL - 1))
    );
}

#[test]
fn restart_quits_takod_when_idle_and_starts_it_again() {
    let home = Arc::new(TempHome::new());
    let first = TestTakod::start_shared(Arc::clone(&home), |_| {});
    let launchd = FakeLaunchd::new(Arc::clone(&home));
    let printed = tako(home.path(), Some(&launchd), &["restart"]);
    assert_eq!(printed.code, EXIT_OK, "{}", printed.errors);
    assert_eq!(
        printed.output,
        format!("Restarting takod.\ntakod {VERSION} runs (protocol {PROTOCOL}).\n")
    );
    assert!(matches!(first.wait_for_exit(), Ok(StopReason::Idle)));
    assert_eq!(launchd.starts(), 1);
    let again = launchd.started.borrow()[0].connect_as(ClientKind::Test);
    again.ping().unwrap();
}

#[test]
fn restart_starts_a_stopped_takod() {
    let home = Arc::new(TempHome::new());
    let launchd = FakeLaunchd::new(Arc::clone(&home));
    let printed = tako(home.path(), Some(&launchd), &["restart"]);
    assert_eq!(printed.code, EXIT_OK, "{}", printed.errors);
    assert_eq!(launchd.starts(), 1);
}

#[test]
fn help_prints_the_usage() {
    let home = TempHome::new();
    let printed = tako(home.path(), None, &["--help"]);
    assert_eq!(printed.code, EXIT_OK);
    assert_eq!(printed.output, format!("{}\n", tako::USAGE));
}

#[test]
fn check_with_good_files_says_no_errors() {
    let takod = TestTakod::start();
    let repo = tempfile::tempdir().unwrap();
    let printed = tako_in(takod.home(), repo.path(), None, &["check"]);
    assert_eq!(printed.code, EXIT_OK, "{}", printed.errors);
    assert_eq!(printed.output, "Checked 2 files. No errors.\n");
}

#[test]
fn check_prints_each_error_with_its_path_line_and_column() {
    let takod = TestTakod::start();
    let home = takod.home();
    fs::write(
        home.join("settings.yaml"),
        "permissions:\n    allow:\n        - exec(ls)\n",
    )
    .unwrap();
    fs::create_dir_all(home.join("agents")).unwrap();
    fs::write(home.join("agents/bad.yaml"), "name: bad\nstart: [\n").unwrap();
    let repo = tempfile::tempdir().unwrap();
    fs::create_dir(repo.path().join(".agents")).unwrap();
    fs::write(
        repo.path().join(".agents/mcp.json"),
        "{\n  \"mcpServers\": {\n    \"tako\": { \"command\": \"x\" }\n  }\n}\n",
    )
    .unwrap();
    let printed = tako(home, None, &["check", repo.path().to_str().unwrap()]);
    assert_eq!(printed.code, EXIT_FAILED, "{}", printed.output);
    assert_eq!(printed.errors, "Checked 4 files: 3 errors.\n");
    let profile = home.join("agents/bad.yaml");
    let settings = home.join("settings.yaml");
    let mcp = fs::canonicalize(repo.path().join(".agents/mcp.json")).unwrap();
    let expected = [
        format!("{}:2:8: error: ", profile.display()),
        format!("{}:3:11: error: exec(ls): ", settings.display()),
        format!("{}:3:5: error: tako: ", mcp.display()),
    ];
    for start in expected {
        assert!(
            printed.output.lines().any(|line| line.starts_with(&start)),
            "{start}\n{}",
            printed.output
        );
    }
}

#[test]
fn check_of_a_missing_folder_is_a_clear_error() {
    let takod = TestTakod::start();
    let printed = tako(takod.home(), None, &["check", "/no/such/folder"]);
    assert_eq!(printed.code, EXIT_FAILED);
    assert_eq!(printed.errors, "No folder at /no/such/folder.\n");
}
