use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use gpui::TestAppContext;
use serde_json::json;
use tako_crash::CrashReport;
use tako_testkit::{FakeTakod, sample};
use tempfile::TempDir;

use super::Harness;
use super::buttons::press;
use crate::crash_question::{self, LastAsked};

const NEWEST: &str = "2026-12-20T08-00-00Z-app.txt";

#[derive(Clone, Default)]
struct Remembered(Rc<RefCell<Option<String>>>);

impl LastAsked for Remembered {
    fn name(&self) -> Option<String> {
        self.0.borrow().clone()
    }

    fn keep(&self, name: &str) {
        *self.0.borrow_mut() = Some(name.to_string());
    }
}

fn crash(home: &Path, time: &str, trace: &str) -> CrashReport {
    let report = CrashReport {
        program: "app".to_string(),
        tako_version: "0.1.0".to_string(),
        macos_version: "26.5.1".to_string(),
        time: time.to_string(),
        trace: trace.to_string(),
    };
    tako_crash::save(home, &report).unwrap();
    report
}

struct AfterACrash {
    harness: Harness,
    remembered: Remembered,
    newest: CrashReport,
    _home: TempDir,
}

fn start(setting: &str, remembered: Remembered, cx: &mut TestAppContext) -> AfterACrash {
    let home = tempfile::tempdir().unwrap();
    crash(home.path(), "2026-12-19T08:00:00Z", "an older crash\n");
    let trace = format!("boom with {}\n", sample::github_token());
    let newest = crash(home.path(), "2026-12-20T08:00:00Z", &trace);
    let (folder, asked) = (home.path().to_path_buf(), remembered.clone());
    cx.update(|cx| crash_question::ask_about_crashes_in(folder, asked, cx));
    let takod = FakeTakod::new();
    let settings = json!({"crash_reports": setting});
    takod.set_settings_file(settings.as_object().cloned().unwrap());
    AfterACrash {
        harness: Harness::start_with(cx, takod, true),
        remembered,
        newest,
        _home: home,
    }
}

#[gpui::test]
fn ask_shows_the_newest_report_and_opens_its_draft(cx: &mut TestAppContext) {
    let crash = start("ask", Remembered::default(), cx);
    assert!(crash.harness.is_on_screen("crash-question", cx));
    assert_eq!(cx.opened_url(), None);
    crash.harness.click("crash-open-draft", cx);
    assert!(!crash.harness.is_on_screen("crash-question", cx));
    let opened = cx.opened_url().unwrap();
    assert_eq!(opened, tako_crash::send_url(&crash.newest));
    assert!(!opened.contains(&sample::github_token()));
    assert_eq!(crash.remembered.name().as_deref(), Some(NEWEST));
}

#[gpui::test]
fn dont_send_and_escape_keep_the_report_here(cx: &mut TestAppContext) {
    for with_escape in [false, true] {
        let crash = start("ask", Remembered::default(), cx);
        if with_escape {
            press(&crash.harness, "escape", cx);
        } else {
            crash.harness.click("crash-dont-send", cx);
        }
        assert!(!crash.harness.is_on_screen("crash-question", cx));
        assert_eq!(cx.opened_url(), None);
        assert_eq!(crash.remembered.name().as_deref(), Some(NEWEST));
    }
}

#[gpui::test]
fn a_report_tako_asked_about_doesnt_ask_again(cx: &mut TestAppContext) {
    let remembered = Remembered::default();
    remembered.keep(NEWEST);
    let crash = start("ask", remembered, cx);
    assert!(!crash.harness.is_on_screen("crash-question", cx));
}

#[gpui::test]
fn always_opens_the_draft_with_no_question(cx: &mut TestAppContext) {
    let crash = start("always", Remembered::default(), cx);
    assert!(!crash.harness.is_on_screen("crash-question", cx));
    assert_eq!(cx.opened_url(), Some(tako_crash::send_url(&crash.newest)));
}

#[gpui::test]
fn never_does_nothing(cx: &mut TestAppContext) {
    let crash = start("never", Remembered::default(), cx);
    assert!(!crash.harness.is_on_screen("crash-question", cx));
    assert_eq!(cx.opened_url(), None);
}
