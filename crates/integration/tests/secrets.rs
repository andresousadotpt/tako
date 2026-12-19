use std::sync::Arc;

use serde_json::{Value, json};
use tako_integration::TestTakod;
use tako_platform::secrets::{self, SecretError};
use tako_protocol::types::{ClientKind, NotFoundData};
use tako_protocol::{CallError, RpcError, code, method};
use tako_redact::{REDACTED, redact};
use tako_testkit::{MemorySecretStore, sample};

fn start_with_store() -> (TestTakod, Arc<MemorySecretStore>) {
    let store = Arc::new(MemorySecretStore::new());
    let shared = Arc::clone(&store);
    let takod = TestTakod::start_with(move |config| config.secrets = shared);
    (takod, store)
}

fn rpc_error<T: std::fmt::Debug>(result: Result<T, CallError>) -> RpcError {
    match result {
        Err(CallError::Rpc(error)) => error,
        other => panic!("expected an error from takod, got {other:?}"),
    }
}

#[test]
fn set_check_and_delete_a_secret() {
    let (takod, store) = start_with_store();
    let client = takod.connect_as(ClientKind::App);
    client
        .set_secret("linear-token", &sample::github_token())
        .unwrap();
    assert!(client.check_secret("linear-token").unwrap().exists);
    client.delete_secret("linear-token").unwrap();
    assert!(!client.check_secret("linear-token").unwrap().exists);
    assert_eq!(store.reads(), 0);
}

#[test]
fn no_method_returns_a_value() {
    let (takod, store) = start_with_store();
    let client = takod.connect_as(ClientKind::App);
    let token = sample::github_token();
    let calls = [
        (
            method::SECRET_SET,
            json!({"name": "linear-token", "value": token}),
        ),
        (method::SECRET_CHECK, json!({"name": "linear-token"})),
        (method::SECRET_DELETE, json!({"name": "linear-token"})),
    ];
    for (name, params) in calls {
        let result: Value = client.call(name, Some(params)).unwrap();
        assert!(
            !result.to_string().contains(&token),
            "{name} sent the value"
        );
    }
    assert_eq!(store.reads(), 0);
}

#[test]
fn deleting_a_missing_secret_is_not_found() {
    let (takod, _store) = start_with_store();
    let client = takod.connect_as(ClientKind::App);
    let error = rpc_error(client.delete_secret("linear-token"));
    assert_eq!(error.code, code::NOT_FOUND);
    let data: NotFoundData = error.data_as().unwrap();
    assert_eq!(
        (data.kind.as_str(), data.id.as_str()),
        ("secret", "linear-token")
    );
}

#[test]
fn a_bad_name_is_refused() {
    let (takod, _store) = start_with_store();
    let client = takod.connect_as(ClientKind::App);
    let error = rpc_error(client.set_secret("../linear-token", "value"));
    assert_eq!(error.code, code::INVALID_PARAMS);
    assert_eq!(error.data, Some(json!({"field": "name"})));
}

#[test]
fn a_refused_store_gives_a_clear_error() {
    let (takod, store) = start_with_store();
    let client = takod.connect_as(ClientKind::App);
    store.fail_next(SecretError::Refused("The keychain is locked".to_string()));
    let error = rpc_error(client.set_secret("linear-token", "value"));
    assert_eq!(error.code, code::SECRET_STORE);
    assert_eq!(
        error.message,
        "The secret store failed: The keychain is locked."
    );
    assert!(!client.check_secret("linear-token").unwrap().exists);
}

#[test]
fn takod_with_no_store_refuses_secrets() {
    let takod = TestTakod::start();
    let client = takod.connect_as(ClientKind::Cli);
    let error = rpc_error(client.check_secret("linear-token"));
    assert_eq!(error.code, code::SECRET_STORE);
}

#[test]
fn secret_methods_need_a_hello() {
    let (takod, _store) = start_with_store();
    let client = takod.connect();
    let error = rpc_error(client.check_secret("linear-token"));
    assert_eq!(error.code, code::HELLO_FIRST);
}

#[test]
fn values_set_through_takod_are_redacted() {
    let (takod, store) = start_with_store();
    let client = takod.connect_as(ClientKind::App);
    let password = sample::password();
    client.set_secret("db-password", &password).unwrap();
    let text = format!("connecting with {password} now");
    let known_values = secrets::values(store.as_ref()).unwrap();
    assert_eq!(
        redact(&text, &known_values),
        format!("connecting with {REDACTED} now")
    );
}
