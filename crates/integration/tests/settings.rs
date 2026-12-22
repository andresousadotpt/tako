use std::fs;
use std::path::Path;

use serde_json::{Value, json};
use tako_integration::{TestTakod, next_notification_named};
use tako_protocol::storage::{FileError, SettingsChanged, SettingsConflictData, SettingsSetParams};
use tako_protocol::types::ClientKind;
use tako_protocol::{CallError, code, method, syntax_themes};
use tako_testkit::TempHome;

const COMMENTED: &str = "\
# My settings
appearance: system   # follows macOS
notify:
    # where each event goes
    bot_stuck: notification
";

fn start_with_settings(text: &str) -> TestTakod {
    let home = TempHome::new();
    fs::write(home.path().join(takod::SETTINGS_FILE), text).unwrap();
    TestTakod::start_in(home, |_| {})
}

fn settings_path(takod: &TestTakod) -> std::path::PathBuf {
    takod.home().join(takod::SETTINGS_FILE)
}

fn save_like_an_editor(path: &Path, text: &str) {
    let temp = path.with_file_name(".settings.yaml.swp");
    fs::write(&temp, text).unwrap();
    fs::rename(&temp, path).unwrap();
}

fn key(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|part| part.to_string()).collect()
}

fn set(key_parts: &[&str], value: Value, shown: Value) -> SettingsSetParams {
    SettingsSetParams {
        key: key(key_parts),
        value,
        shown,
    }
}

fn changed_keys(takod_app: &tako_protocol::Client) -> Vec<Vec<String>> {
    let notification = next_notification_named(takod_app, method::SETTINGS_CHANGED);
    let changed: SettingsChanged = serde_json::from_value(notification.params.unwrap()).unwrap();
    changed.keys
}

fn rpc_error(result: Result<tako_protocol::types::Empty, CallError>) -> tako_protocol::RpcError {
    match result {
        Err(CallError::Rpc(error)) => error,
        other => panic!("expected an error, got {other:?}"),
    }
}

#[test]
fn a_hand_edit_reaches_a_running_takod() {
    let takod = start_with_settings(COMMENTED);
    let app = takod.connect_as(ClientKind::App);
    assert_eq!(
        app.get_settings().unwrap().values["appearance"],
        json!("system")
    );

    save_like_an_editor(&settings_path(&takod), &COMMENTED.replace("system", "dark"));

    assert_eq!(changed_keys(&app), vec![key(&["appearance"])]);
    assert_eq!(
        app.get_settings().unwrap().values["appearance"],
        json!("dark")
    );
}

#[test]
fn a_write_in_place_reaches_a_running_takod() {
    let takod = start_with_settings(COMMENTED);
    let app = takod.connect_as(ClientKind::App);
    fs::write(
        settings_path(&takod),
        format!("{COMMENTED}learning_dial: deep\n"),
    )
    .unwrap();
    assert_eq!(changed_keys(&app), vec![key(&["learning_dial"])]);
}

#[test]
fn a_change_to_your_syntax_themes_reaches_the_app() {
    let takod = start_with_settings(COMMENTED);
    let app = takod.connect_as(ClientKind::App);
    let folder = syntax_themes::folder(takod.home());
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("mine.json"), "{").unwrap();
    assert_eq!(changed_keys(&app), vec![key(&[syntax_themes::SETTING])]);
    let found = app.check_files(Vec::new()).unwrap();
    assert_eq!(found.errors[0].path, folder.join("mine.json"));
    assert_eq!(found.errors[0].line, Some(1));
}

#[test]
fn an_app_write_keeps_comments_and_every_other_line() {
    let takod = start_with_settings(COMMENTED);
    let app = takod.connect_as(ClientKind::App);
    app.set_setting(&set(
        &["notify", "bot_stuck"],
        json!("in-tako"),
        json!("notification"),
    ))
    .unwrap();

    assert_eq!(changed_keys(&app), vec![key(&["notify", "bot_stuck"])]);
    let on_disk = fs::read_to_string(settings_path(&takod)).unwrap();
    assert_eq!(
        on_disk,
        COMMENTED.replace("bot_stuck: notification", "bot_stuck: in-tako")
    );
    assert_eq!(
        app.get_settings().unwrap().values["notify"]["bot_stuck"],
        json!("in-tako")
    );
}

#[test]
fn a_write_into_a_new_home_keeps_the_docs_link() {
    let takod = TestTakod::start();
    let app = takod.connect_as(ClientKind::App);
    app.set_setting(&set(&["appearance"], json!("dark"), Value::Null))
        .unwrap();
    let on_disk = fs::read_to_string(settings_path(&takod)).unwrap();
    assert_eq!(
        on_disk,
        format!("{}appearance: dark\n", takod::NEW_SETTINGS)
    );
}

#[test]
fn a_key_you_changed_in_the_file_is_a_conflict() {
    let takod = start_with_settings(COMMENTED);
    let app = takod.connect_as(ClientKind::App);
    let by_hand = COMMENTED.replace("system", "light");
    fs::write(settings_path(&takod), &by_hand).unwrap();

    let error = rpc_error(app.set_setting(&set(&["appearance"], json!("dark"), json!("system"))));

    assert_eq!(error.code, code::SETTINGS_CONFLICT);
    let conflict: SettingsConflictData = error.data_as().unwrap();
    assert_eq!(conflict.key, key(&["appearance"]));
    assert_eq!(conflict.file_value, json!("light"));
    assert_eq!(fs::read_to_string(settings_path(&takod)).unwrap(), by_hand);
}

#[test]
fn a_broken_file_keeps_the_last_good_settings_and_refuses_writes() {
    let takod = start_with_settings(COMMENTED);
    let app = takod.connect_as(ClientKind::App);
    let broken = "appearance: [dark\n";
    save_like_an_editor(&settings_path(&takod), broken);

    let notification = next_notification_named(&app, method::FILE_FAILED);
    let failure: FileError = serde_json::from_value(notification.params.unwrap()).unwrap();
    assert!(failure.line.is_some());
    let settings = app.get_settings().unwrap();
    assert_eq!(settings.values["appearance"], json!("system"));
    assert_eq!(settings.error, Some(failure));

    let error = rpc_error(app.set_setting(&set(&["appearance"], json!("dark"), json!("system"))));
    assert_eq!(error.code, code::SETTINGS_BROKEN);
    assert_eq!(fs::read_to_string(settings_path(&takod)).unwrap(), broken);
}

#[test]
fn a_set_with_no_key_is_invalid() {
    let takod = start_with_settings(COMMENTED);
    let app = takod.connect_as(ClientKind::App);
    let error = rpc_error(app.set_setting(&set(&[], json!("dark"), Value::Null)));
    assert_eq!(error.code, code::INVALID_PARAMS);
}
