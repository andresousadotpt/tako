use std::time::Duration;

use tako_integration::TestTakod;
use tako_protocol::types::{ClientKind, MismatchData};
use tako_protocol::{CallError, PROTOCOL, VERSION, code};

fn error_code<T: std::fmt::Debug>(result: Result<T, CallError>) -> i32 {
    match result {
        Err(CallError::Rpc(error)) => error.code,
        other => panic!("expected an error from takod, got {other:?}"),
    }
}

#[test]
fn hello_returns_the_versions_and_pid() {
    let takod = TestTakod::start();
    let hello = takod.connect().hello(ClientKind::Test).unwrap();
    assert_eq!(hello.protocol, PROTOCOL);
    assert_eq!(hello.version, VERSION);
    assert_eq!(hello.pid, std::process::id());
}

#[test]
fn a_method_before_hello_gets_hello_first() {
    let takod = TestTakod::start();
    let client = takod.connect();
    assert_eq!(error_code(client.ping()), code::HELLO_FIRST);
    assert_eq!(error_code(client.list_sessions()), code::HELLO_FIRST);
}

#[test]
fn a_mismatch_gives_a_clear_error_and_keeps_the_stable_core() {
    let takod = TestTakod::start();
    let client = takod.connect();
    let Err(CallError::Rpc(error)) = client.hello_with_protocol(ClientKind::Cli, PROTOCOL + 1)
    else {
        panic!("takod took another protocol");
    };
    assert_eq!(error.code, code::PROTOCOL_MISMATCH);
    assert_eq!(
        error.message,
        format!(
            "takod runs protocol {PROTOCOL}, but this client needs {}.",
            PROTOCOL + 1
        )
    );
    let data: MismatchData = error.data_as().unwrap();
    assert_eq!(data.takod_protocol, PROTOCOL);
    assert_eq!(data.takod_version, VERSION);
    assert_eq!((data.arms, data.bots, data.shells), (0, 0, 0));

    client.ping().unwrap();
    assert!(client.status().unwrap().terminals.is_empty());
    assert_eq!(error_code(client.list_sessions()), code::HELLO_FIRST);
    assert_eq!(error_code(client.stop_all()), code::HELLO_FIRST);
}

#[test]
fn hello_with_bad_params_names_the_field() {
    let takod = TestTakod::start();
    let client = takod.connect();
    let params = serde_json::json!({"protocol": PROTOCOL, "client": "robot", "version": "0"});
    let result = client.call::<serde_json::Value>(tako_protocol::method::HELLO, Some(params));
    let Err(CallError::Rpc(error)) = result else {
        panic!("takod took a bad client");
    };
    assert_eq!(error.code, code::INVALID_PARAMS);
    assert_eq!(error.data, Some(serde_json::json!({"field": "client"})));
}

#[test]
fn a_connection_with_no_hello_is_closed() {
    let takod = TestTakod::start_with(|config| config.hello_timeout = Duration::from_millis(100));
    let mut raw = takod.connect_raw();
    assert_eq!(raw.read_json(), None);
}
