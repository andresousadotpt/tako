use std::fs;

use tako_crash::CrashReports;
use tako_integration::TestTakod;
use tako_protocol::types::ClientKind;
use tako_testkit::TempHome;

fn crash_reports_with_settings(text: &str) -> CrashReports {
    let home = TempHome::new();
    fs::write(home.path().join(takod::SETTINGS_FILE), text).unwrap();
    let takod = TestTakod::start_in(home, |_| {});
    let app = takod.connect_as(ClientKind::App);
    CrashReports::from_settings(&app.get_settings().unwrap().values)
}

#[test]
fn the_app_reads_crash_reports_from_the_settings_store() {
    assert_eq!(
        crash_reports_with_settings("crash_reports: always\n"),
        CrashReports::Always
    );
    assert_eq!(
        crash_reports_with_settings("crash_reports: never\n"),
        CrashReports::Never
    );
}

#[test]
fn a_new_settings_file_asks_each_time() {
    assert_eq!(
        crash_reports_with_settings(takod::NEW_SETTINGS),
        CrashReports::Ask
    );
}
