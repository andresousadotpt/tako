use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt};

use tako_integration::TestTakod;
use tako_protocol::CallError;
use tako_protocol::types::ClientKind;

fn mode(path: &std::path::Path) -> u32 {
    fs::metadata(path).unwrap().mode() & 0o777
}

#[test]
fn home_is_0700_and_socket_is_0600() {
    let takod = TestTakod::start();
    assert_eq!(mode(takod.home()), 0o700);
    assert_eq!(mode(&takod.socket_path()), 0o600);
}

#[test]
fn an_open_home_folder_is_set_to_0700() {
    let home = tako_testkit::TempHome::new();
    fs::set_permissions(home.path(), fs::Permissions::from_mode(0o755)).unwrap();
    let takod = TestTakod::start_in(home, |_| {});
    assert_eq!(mode(takod.home()), 0o700);
}

#[test]
fn another_user_is_refused_with_no_reply() {
    let other_user = takod::own_user_id() + 1;
    let takod = TestTakod::start_with(|config| config.user_id = other_user);
    let client = takod.connect();
    let refused = client.hello(ClientKind::Cli);
    assert!(
        matches!(refused, Err(CallError::Closed | CallError::Io(_))),
        "{refused:?}"
    );

    let mut raw = takod.connect_raw();
    raw.send_line(br#"{"jsonrpc":"2.0","id":1,"method":"takod.ping"}"#);
    assert_eq!(raw.read_json(), None);
}
