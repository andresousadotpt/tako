use std::os::unix::net::UnixListener;

use tako_integration::TestTakod;
use tako_protocol::types::ClientKind;
use tako_testkit::TempHome;
use takod::{Config, ServeError};

#[test]
fn a_stale_socket_is_replaced() {
    let home = TempHome::new();
    drop(UnixListener::bind(home.socket_path()).unwrap());
    assert!(home.socket_path().exists());
    let takod = TestTakod::start_in(home, |_| {});
    takod.connect_as(ClientKind::Test).ping().unwrap();
}

#[test]
fn a_second_takod_on_the_same_home_quits() {
    let takod = TestTakod::start();
    let second = takod::run(Config::new(takod.home().to_path_buf()));
    assert!(matches!(second, Err(ServeError::AlreadyRunning)));
    takod.connect_as(ClientKind::Test).ping().unwrap();
}
