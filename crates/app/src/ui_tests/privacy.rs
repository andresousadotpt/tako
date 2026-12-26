use std::fs;
use std::sync::Arc;

use gpui::TestAppContext;
use serde_json::{Value, json};
use tako_protocol::{RpcError, method};
use tako_testkit::FakeTakod;

use super::Harness;
use crate::settings_page::sections::Section;
use crate::tako_home;

fn open(takod: Arc<FakeTakod>, cx: &mut TestAppContext) -> Harness {
    let harness = Harness::start_with(cx, takod, true);
    harness.click("open-settings", cx);
    harness.click(Section::PrivacyAndData.id(), cx);
    harness
}

fn filevault(state: &str) -> Value {
    json!({"state": state, "warn": false})
}

fn rebuilding(is_rebuilding: bool) -> Value {
    json!({"rebuilding": is_rebuilding, "roots": []})
}

fn a_second_later(cx: &mut TestAppContext) {
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    cx.run_until_parked();
}

#[gpui::test]
fn the_legend_names_only_what_takes_space(cx: &mut TestAppContext) {
    let home = tempfile::tempdir().unwrap();
    fs::create_dir(home.path().join("notes")).unwrap();
    fs::write(home.path().join("notes/a.md"), "a note").unwrap();
    fs::write(home.path().join("settings.yaml"), "").unwrap();
    let path = home.path().to_path_buf();
    cx.update(|cx| tako_home::is_in(path, cx));
    let harness = open(FakeTakod::new(), cx);
    assert!(harness.is_on_screen("size-of-Notes", cx));
    assert!(!harness.is_on_screen("size-of-Worktrees", cx));
    assert!(!harness.is_on_screen("size-of-Everything else", cx));
}

#[gpui::test]
fn rebuild_follows_the_rebuild_until_it_ends(cx: &mut TestAppContext) {
    let harness = open(FakeTakod::new(), cx);
    harness
        .takod
        .set_reply(method::INDEX_STATUS, rebuilding(true));
    harness.click("rebuild-indexes", cx);
    assert_eq!(harness.takod.sent(method::INDEX_REBUILD).len(), 1);
    assert!(harness.is_on_screen("rebuilding-indexes", cx));
    a_second_later(cx);
    assert!(harness.is_on_screen("rebuilding-indexes", cx));
    harness
        .takod
        .set_reply(method::INDEX_STATUS, rebuilding(false));
    a_second_later(cx);
    assert!(harness.is_on_screen("rebuild-indexes", cx));
}

#[gpui::test]
fn a_rebuild_that_already_runs_shows(cx: &mut TestAppContext) {
    let takod = FakeTakod::new();
    takod.set_reply(method::INDEX_STATUS, rebuilding(true));
    let harness = open(takod, cx);
    assert!(harness.is_on_screen("rebuilding-indexes", cx));
}

#[gpui::test]
fn a_rebuild_that_cant_start_says_why(cx: &mut TestAppContext) {
    let takod = FakeTakod::new();
    takod.fail_with(method::INDEX_REBUILD, RpcError::internal("no space"));
    let harness = open(takod, cx);
    harness.click("rebuild-indexes", cx);
    assert!(harness.is_on_screen("setting-indexes-failure", cx));
    assert!(harness.is_on_screen("rebuild-indexes", cx));
}

#[gpui::test]
fn filevault_shows_that_it_is_on(cx: &mut TestAppContext) {
    let harness = open(FakeTakod::new(), cx);
    assert!(harness.is_on_screen("filevault-is-on", cx));
}

#[gpui::test]
fn filevault_off_opens_system_settings(cx: &mut TestAppContext) {
    let takod = FakeTakod::new();
    takod.set_reply(method::FILEVAULT_CHECK, filevault("off"));
    let harness = open(takod, cx);
    assert!(harness.is_on_screen("setting-disk-encryption-problem", cx));
    harness.click("open-filevault-settings", cx);
    let opened = cx.opened_url().unwrap();
    assert!(opened.ends_with("com.apple.preference.security?FileVault"));
}

#[gpui::test]
fn a_new_link_checks_your_mac_again(cx: &mut TestAppContext) {
    let harness = open(FakeTakod::new(), cx);
    let before = harness.takod.sent(method::FILEVAULT_CHECK).len();
    harness.click(Section::General.id(), cx);
    harness.click(Section::PrivacyAndData.id(), cx);
    assert_eq!(harness.takod.sent(method::FILEVAULT_CHECK).len(), before);
    harness.click("page-notes", cx);
    harness.click("open-settings", cx);
    assert_eq!(
        harness.takod.sent(method::FILEVAULT_CHECK).len(),
        before + 1
    );
}

#[gpui::test]
fn each_crash_report_card_writes_its_value(cx: &mut TestAppContext) {
    let harness = open(FakeTakod::new(), cx);
    assert!(harness.is_on_screen("pick-crash-reports-0-picked", cx));
    for (card, value) in [
        ("pick-crash-reports-Always", "always"),
        ("pick-crash-reports-Never", "never"),
        ("pick-crash-reports-Ask each time", "ask"),
    ] {
        harness.click(card, cx);
        let write = harness.takod.settings_writes().pop().unwrap();
        assert_eq!(write.key, ["crash_reports"]);
        assert_eq!(write.value, json!(value));
    }
}
