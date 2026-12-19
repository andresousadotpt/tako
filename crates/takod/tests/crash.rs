use std::fs;
use std::process::Command;
use std::time::Duration;

use tako_crash::{CrashReport, FORCE_PANIC_VARIABLE};
use tako_protocol::home::HOME_VARIABLE;
use tako_redact::REDACTED;
use tako_testkit::process::status_within;
use tako_testkit::{TempHome, sample};

const WAIT: Duration = Duration::from_secs(10);

#[test]
fn a_forced_panic_leaves_a_scrubbed_report_and_a_log_line() {
    let home = TempHome::new();
    let token = sample::github_token();
    let status = status_within(
        Command::new(env!("CARGO_BIN_EXE_takod"))
            .env(HOME_VARIABLE, home.path())
            .env(FORCE_PANIC_VARIABLE, format!("forced panic with {token}")),
        WAIT,
    );
    assert!(!status.success());

    let reports = tako_crash::reports(home.path()).unwrap();
    assert_eq!(reports.len(), 1);
    let text = fs::read_to_string(&reports[0]).unwrap();
    assert!(!text.contains(&token));
    let report = CrashReport::parse(&text).unwrap();
    assert_eq!(report.program, "takod");
    assert!(
        report
            .trace
            .contains(&format!("forced panic with {REDACTED}"))
    );
    assert!(report.trace.contains("Stack trace:"));
    if let Some(user_home) = std::env::home_dir() {
        assert!(!text.contains(user_home.to_str().unwrap()));
    }

    let logs = fs::read_dir(home.path().join(tako_trace::LOGS_IN_TAKO_HOME)).unwrap();
    let log_text: String = logs
        .map(|entry| fs::read_to_string(entry.unwrap().path()).unwrap())
        .collect();
    assert!(log_text.contains("crashed"), "the log holds: {log_text}");
    assert!(!log_text.contains(&token));
}
