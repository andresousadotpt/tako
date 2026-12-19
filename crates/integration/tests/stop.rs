use tako_integration::{TestTakod, next_notification};
use tako_protocol::types::{ClientKind, Status, StopAllResult, StopReason, Stopping};
use tako_protocol::{CallError, method};

#[test]
fn stop_all_replies_then_says_stopping_and_quits() {
    let takod = TestTakod::start();
    let app = takod.connect_as(ClientKind::App);
    let stopped = app.stop_all().unwrap();
    assert_eq!(stopped, StopAllResult::default());

    let notification = next_notification(&app);
    assert_eq!(notification.method, method::STOPPING);
    let stopping: Stopping = serde_json::from_value(notification.params.unwrap()).unwrap();
    assert_eq!(stopping.reason, StopReason::StopAll);

    let socket = takod.socket_path();
    assert!(matches!(takod.wait_for_exit(), Ok(StopReason::StopAll)));
    assert!(!socket.exists());
    assert!(matches!(
        app.ping(),
        Err(CallError::Closed | CallError::Io(_))
    ));
}

#[test]
fn quit_when_idle_drains_then_quits_when_idle() {
    let takod = TestTakod::start();
    let app = takod.connect_as(ClientKind::App);
    app.quit_when_idle().unwrap();

    let changed = next_notification(&app);
    assert_eq!(changed.method, method::STATUS_CHANGED);
    let status: Status = serde_json::from_value(changed.params.unwrap()).unwrap();
    assert!(status.draining);

    let stopping = next_notification(&app);
    assert_eq!(stopping.method, method::STOPPING);
    let stopping: Stopping = serde_json::from_value(stopping.params.unwrap()).unwrap();
    assert_eq!(stopping.reason, StopReason::Idle);
    assert!(matches!(takod.wait_for_exit(), Ok(StopReason::Idle)));
}
