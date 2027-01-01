#![cfg(all(target_os = "macos", debug_assertions))]

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use serde_json::{Value, json};
use tako_integration::arms::rpc_error;
use tako_integration::development_build::DevelopmentBuild;
use tako_integration::{RawConnection, TestTakod};
use tako_protocol::pull_request::{DraftChange, PullRequestEditParams, PullRequestOpenParams};
use tako_protocol::types::{ClientKind, SessionId};
use tako_protocol::{CallError, PROTOCOL, RpcError, code, method};
use tako_testkit::FixedSystemProtection;
use takod::app_check::AppRule;
use tempfile::TempDir;

const FAKE_APP: &str = env!("CARGO_BIN_EXE_fake-app");
const LIST: &str = "terminal.list";
const METHODS_FOR_THE_APP: [&str; 18] = [
    "terminal.open",
    "terminal.list",
    "terminal.attach",
    "terminal.resize",
    "terminal.set_colors",
    "terminal.clear",
    "terminal.close",
    "terminal.not_a_method",
    "pull_request.edit",
    "pull_request.open",
    "folder.undo",
    "folder.redo",
    "scratch.save_as",
    "schedule.saw_run",
    "schedule.run_now",
    "schedule.set_on",
    "schedule.add",
    "schedule.delete",
];

struct SignedApp {
    takod: TestTakod,
    program: PathBuf,
    _home: TempDir,
}

impl SignedApp {
    fn start() -> SignedApp {
        let home = tempfile::tempdir().unwrap();
        let program = DevelopmentBuild::with_app(home.path(), FAKE_APP).copy_app();
        let rule = AppRule::Development(program.clone());
        SignedApp {
            takod: TestTakod::start_with(|config| config.app_rule = rule),
            program,
            _home: home,
        }
    }

    fn run(&self, mode: &str) -> Vec<String> {
        run(&self.program, mode, &self.takod)
    }

    fn shell_with_the_socket_as_output(
        &self,
        connection: &RawConnection,
        script: &str,
        says: &str,
    ) -> Running {
        let child = Command::new("/bin/sh")
            .args(["-c", script, "sh"])
            .arg(&self.program)
            .arg(says)
            .stdin(Stdio::null())
            .stdout(Stdio::from(connection.share()))
            .spawn()
            .unwrap();
        Running(child)
    }

    fn says(&self, connection: &RawConnection, line: &str) -> Running {
        let script = r#"exec "$1" say 5 "$2" 5>&1 >/dev/null"#;
        self.shell_with_the_socket_as_output(connection, script, line)
    }
}

fn run(program: &Path, mode: &str, takod: &TestTakod) -> Vec<String> {
    let output = Command::new(program)
        .arg(mode)
        .arg(takod.socket_path())
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let text = String::from_utf8(output.stdout).unwrap();
    text.lines().map(str::to_string).collect()
}

fn refused() -> String {
    code::ONLY_THE_APP.to_string()
}

fn admitted() -> String {
    code::INVALID_PARAMS.to_string()
}

fn request(id: u64, method: &str, params: Value) -> String {
    json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }).to_string()
}

fn send(connection: &mut RawConnection, id: u64, method: &str, params: Value) {
    connection.send_line(request(id, method, params).as_bytes());
}

fn answer_to(connection: &mut RawConnection, id: u64) -> Value {
    loop {
        let message = connection.read_json().expect("takod closed the connection");
        if message["id"] == json!(id) {
            return message;
        }
    }
}

fn hello_as_the_app(takod: &TestTakod) -> RawConnection {
    let mut connection = takod.connect_raw();
    let hello = json!({ "protocol": PROTOCOL, "client": "app", "version": "0.1.0" });
    send(&mut connection, 1, method::HELLO, hello);
    answer_to(&mut connection, 1);
    connection
}

fn assert_refused(answer: &Value) {
    assert_eq!(
        answer["error"]["code"],
        json!(code::ONLY_THE_APP),
        "{answer}"
    );
}

struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn the_app_can_use_terminals() {
    let app = SignedApp::start();
    assert_eq!(app.run("use"), [admitted(), admitted()]);
}

#[test]
fn every_method_for_the_app_is_refused_without_the_check() {
    let app = SignedApp::start();
    let client = app.takod.connect_as(ClientKind::App);
    for method in METHODS_FOR_THE_APP {
        match client.call::<Value>(method, None) {
            Err(CallError::Rpc(error)) => assert_eq!(error.code, code::ONLY_THE_APP, "{method}"),
            other => panic!("{method} gave {other:?}"),
        }
    }
}

#[test]
fn another_program_can_read_pull_requests_but_not_edit_or_open_them() {
    let takod = TestTakod::start();
    let client = takod.connect_as(ClientKind::App);
    let session = SessionId("none".to_string());
    let edit = PullRequestEditParams {
        session: session.clone(),
        change: DraftChange::Summary {
            text: "Retry failed uploads".to_string(),
        },
    };
    let open = PullRequestOpenParams {
        session: session.clone(),
        revision: 0,
        passed_secrets: Vec::new(),
    };
    let edited = rpc_error(client.edit_pull_requests(&edit));
    assert_eq!(edited.code, code::ONLY_THE_APP);
    let opened = rpc_error(client.open_pull_requests(&open));
    assert_eq!(opened.code, code::ONLY_THE_APP);
    let read = rpc_error(client.pull_requests(&session));
    assert_eq!(read.code, code::NOT_FOUND);
}

#[test]
fn a_mac_without_system_protection_refuses_pushes_with_their_own_text() {
    let takod = TestTakod::start_with(|config| {
        config.app_rule = AppRule::ThisProcess;
        config.system_protection = Arc::new(FixedSystemProtection::Off);
    });
    let client = takod.connect_as(ClientKind::App);
    let session = SessionId("none".to_string());
    let open = PullRequestOpenParams {
        session: session.clone(),
        revision: 0,
        passed_secrets: Vec::new(),
    };
    let opened = rpc_error(client.open_pull_requests(&open));
    assert_eq!(opened, RpcError::system_protection_is_off_for_pushes());
    let listed = rpc_error(client.list_terminals(&session));
    assert_eq!(listed, RpcError::system_protection_is_off());
    let read = rpc_error(client.pull_requests(&session));
    assert_eq!(read.code, code::NOT_FOUND);
}

#[test]
fn another_program_that_says_it_is_the_app_is_refused() {
    for rule in [
        AppRule::Development(FAKE_APP.into()),
        AppRule::Development(Path::new("/no/such/app").into()),
        AppRule::NoProgram,
    ] {
        let takod = TestTakod::start_with(|config| config.app_rule = rule);
        let client = takod.connect_as(ClientKind::App);
        match client.call_as_app::<Value>(LIST, &json!({})) {
            Err(CallError::Rpc(error)) => assert_eq!(error.code, code::ONLY_THE_APP),
            other => panic!("another program got {other:?}"),
        }
        client.ping().unwrap();
    }
}

#[test]
fn a_takod_with_default_settings_refuses_other_programs() {
    let takod = TestTakod::start();
    assert_eq!(
        run(Path::new(FAKE_APP), "use", &takod),
        [refused(), refused()]
    );
}

#[test]
fn a_program_that_connects_and_then_becomes_the_app_is_refused() {
    let app = SignedApp::start();
    let mut connection = hello_as_the_app(&app.takod);
    let start = request(2, method::APP_CHECK_START, json!({}));
    let script = format!(r#"printf '%s\n' '{start}'; exec "$1" say 2 "$2" 2>/dev/null >&2"#);
    let _app = app.shell_with_the_socket_as_output(&connection, &script, "");
    let answer = answer_to(&mut connection, 2);
    let code = &answer["result"]["code"];
    if code.is_null() {
        assert_refused(&answer);
    }
    let finish = json!({ "code": code.as_str().unwrap_or_default() });
    send(&mut connection, 3, method::APP_CHECK_FINISH, finish);
    assert_refused(&answer_to(&mut connection, 3));
    send(&mut connection, 4, LIST, json!({}));
    assert_refused(&answer_to(&mut connection, 4));
}

#[test]
fn a_code_the_app_asked_for_is_no_use_to_another_program() {
    let app = SignedApp::start();
    let mut connection = hello_as_the_app(&app.takod);
    let start = request(2, method::APP_CHECK_START, json!({}));
    let _app = app.says(&connection, &start);
    let code = answer_to(&mut connection, 2)["result"]["code"].clone();
    assert!(code.is_string(), "the app gets a code");
    let finish = json!({ "code": code });
    send(&mut connection, 3, method::APP_CHECK_FINISH, finish.clone());
    assert_refused(&answer_to(&mut connection, 3));
    let _second_app = app.says(&connection, &request(4, method::APP_CHECK_FINISH, finish));
    assert_refused(&answer_to(&mut connection, 4));
    send(&mut connection, 5, LIST, json!({}));
    assert_refused(&answer_to(&mut connection, 5));
}

#[test]
fn the_app_cant_finish_a_check_another_program_started() {
    let app = SignedApp::start();
    let mut connection = hello_as_the_app(&app.takod);
    send(&mut connection, 2, method::APP_CHECK_START, json!({}));
    assert_refused(&answer_to(&mut connection, 2));
    let finish = request(3, method::APP_CHECK_FINISH, json!({ "code": "" }));
    let _app = app.says(&connection, &finish);
    assert_refused(&answer_to(&mut connection, 3));
}

#[test]
fn an_app_that_prints_to_the_connection_is_refused() {
    let app = SignedApp::start();
    let mut connection = hello_as_the_app(&app.takod);
    let start = request(2, method::APP_CHECK_START, json!({}));
    let script = r#"exec "$1" say 1 "$2""#;
    let _app = app.shell_with_the_socket_as_output(&connection, script, &start);
    assert_refused(&answer_to(&mut connection, 2));
}

#[test]
fn a_request_queued_behind_the_right_answer_is_refused() {
    let app = SignedApp::start();
    let outcomes = app.run("queue");
    assert_eq!(outcomes, ["ok".to_string(), refused(), admitted()]);
}

#[test]
fn a_program_with_a_copy_of_the_apps_connection_is_refused() {
    let app = SignedApp::start();
    assert_eq!(app.run("share"), [refused(), admitted()]);
}

#[test]
fn the_app_must_be_the_only_holder_of_its_connection() {
    let app = SignedApp::start();
    let outcomes = app.run("held-twice");
    assert_eq!(
        outcomes,
        [refused(), refused(), "ok".to_string(), admitted()]
    );
}

#[test]
fn the_app_can_use_terminals_while_it_and_takod_start_programs_all_the_time() {
    let app = SignedApp::start();
    let is_done = AtomicBool::new(false);
    let lines = thread::scope(|scope| {
        scope.spawn(|| {
            while !is_done.load(Ordering::Relaxed) {
                Command::new("/usr/bin/true").status().unwrap();
            }
        });
        let lines = app.run("busy");
        is_done.store(true, Ordering::Relaxed);
        lines
    });
    for line in &lines {
        println!("{line}");
        let (answer, _) = line.split_once(' ').unwrap();
        assert_eq!(answer, admitted(), "{lines:?}");
    }
}

#[test]
fn a_program_the_app_starts_doesnt_get_its_connection() {
    let app = SignedApp::start();
    let counts: Vec<u32> = app
        .run("children")
        .iter()
        .map(|count| count.parse().unwrap())
        .collect();
    let from_this_test = counts[0];
    assert_eq!(counts[1..], [from_this_test, from_this_test + 1]);
}
