use serde_json::json;
use tako_integration::{TestTakod, next_notification_named, next_request};
use tako_protocol::notifier::{About, AppShowParams};
use tako_protocol::types::{ClientKind, SessionOpenResult, Status};
use tako_protocol::{CallError, Outcome, code, method};

#[test]
fn two_clients_call_methods_and_get_notifications() {
    let takod = TestTakod::start();
    let first = takod.connect_as(ClientKind::App);
    let second = takod.connect_as(ClientKind::App);
    first.ping().unwrap();
    second.ping().unwrap();

    let folder = tempfile::tempdir().unwrap();
    let cli = takod.connect_as(ClientKind::Cli);
    let opening = std::thread::spawn(move || {
        let opened = cli.open_session(vec![folder.path().to_path_buf()]);
        (opened, folder)
    });

    for app in [&first, &second] {
        let notification = next_notification_named(app, method::STATUS_CHANGED);
        let status: Status = serde_json::from_value(notification.params.unwrap()).unwrap();
        assert_eq!(status.sessions, 1);
    }

    let request = next_request(&second);
    assert_eq!(request.method, method::APP_SHOW);
    second
        .respond(request.id, Outcome::Success(json!({})))
        .unwrap();
    let (opened, _folder) = opening.join().unwrap();
    let opened: SessionOpenResult = opened.unwrap();
    assert!(opened.shown);
    let shown: AppShowParams = serde_json::from_value(request.params.unwrap()).unwrap();
    assert_eq!(shown.about, About::Session(opened.session));
}

#[test]
fn a_cli_client_gets_no_notifications() {
    let takod = TestTakod::start();
    let cli = takod.connect_as(ClientKind::Cli);
    let folder = tempfile::tempdir().unwrap();
    cli.open_session(vec![folder.path().to_path_buf()]).unwrap();
    assert!(cli.notifications().try_recv().is_err());
}

#[test]
fn with_no_app_the_session_waits_until_an_app_says_hello() {
    let takod = TestTakod::start();
    let cli = takod.connect_as(ClientKind::Cli);
    let folder = tempfile::tempdir().unwrap();
    let opened = cli.open_session(vec![folder.path().to_path_buf()]).unwrap();
    assert!(!opened.shown);

    let app = takod.connect_as(ClientKind::App);
    let request = next_request(&app);
    assert_eq!(request.method, method::APP_SHOW);
    let shown: AppShowParams = serde_json::from_value(request.params.unwrap()).unwrap();
    assert_eq!(shown.about, About::Session(opened.session));
}

#[test]
fn an_app_error_means_not_shown() {
    let takod = TestTakod::start();
    let app = takod.connect_as(ClientKind::App);
    let cli = takod.connect_as(ClientKind::Cli);
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().to_path_buf();
    let opening = std::thread::spawn(move || cli.open_session(vec![path]));
    let request = next_request(&app);
    let refusal = tako_protocol::RpcError::method_not_found(&request.method);
    app.respond(request.id, Outcome::Failure(refusal)).unwrap();
    assert!(!opening.join().unwrap().unwrap().shown);
}

#[test]
fn session_list_is_newest_first() {
    let takod = TestTakod::start();
    let cli = takod.connect_as(ClientKind::Cli);
    let api = tempfile::tempdir().unwrap();
    let web = tempfile::tempdir().unwrap();
    let first = cli.open_session(vec![api.path().to_path_buf()]).unwrap();
    let second = cli.open_session(vec![web.path().to_path_buf()]).unwrap();

    let sessions = cli.list_sessions().unwrap().sessions;
    let ids: Vec<_> = sessions.iter().map(|s| s.session.clone()).collect();
    assert_eq!(ids, vec![second.session, first.session]);
    assert_eq!(sessions[1].folders, vec![api.path().to_path_buf()]);
    assert_eq!(cli.status().unwrap().sessions, 2);
}

#[test]
fn a_new_session_in_the_same_folder_is_another_session() {
    let takod = TestTakod::start();
    let cli = takod.connect_as(ClientKind::Cli);
    let api = tempfile::tempdir().unwrap();
    let folders = vec![api.path().to_path_buf()];
    let first = cli.open_session(folders.clone()).unwrap().session;
    let new = cli.open_new_session(folders.clone(), None).unwrap().session;
    assert_ne!(new, first);
    assert_eq!(cli.open_session(folders).unwrap().session, new);
    assert_eq!(cli.status().unwrap().sessions, 2);
}

#[test]
fn a_missing_folder_is_a_bad_folder() {
    let takod = TestTakod::start();
    let cli = takod.connect_as(ClientKind::Cli);
    let missing = takod.home().join("apii");
    let Err(CallError::Rpc(error)) = cli.open_session(vec![missing.clone()]) else {
        panic!("session.open took a missing folder");
    };
    assert_eq!(error.code, code::BAD_FOLDER);
    assert_eq!(error.data, Some(json!({"path": missing})));
}
