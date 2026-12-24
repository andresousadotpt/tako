use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::TestAppContext;
use gpui_component::ActiveTheme;
use tako_testkit::FakeTakod;

use super::{Harness, appearance_file, mismatch};
use crate::actions::{UseDarkAppearance, UseLightAppearance};
use crate::appearance::{self, Memory};

#[derive(Clone, Default)]
struct FakeMemory(Rc<RefCell<Option<String>>>);

impl FakeMemory {
    fn with(appearance: &str) -> FakeMemory {
        FakeMemory(Rc::new(RefCell::new(Some(appearance.to_string()))))
    }
}

impl Memory for FakeMemory {
    fn last(&self) -> Option<String> {
        self.0.borrow().clone()
    }

    fn keep(&self, appearance: &str) {
        self.0.replace(Some(appearance.to_string()));
    }
}

fn start(memory: &FakeMemory, takod: Arc<FakeTakod>, cx: &mut TestAppContext) -> Harness {
    let memory = memory.clone();
    cx.update(|cx| appearance::keep_in(memory, cx));
    Harness::start_with(cx, takod, true)
}

fn old_takod() -> Arc<FakeTakod> {
    let takod = FakeTakod::new();
    takod.set_settings_file(appearance_file("dark"));
    takod.fail_hello_with(mismatch(1));
    takod
}

fn is_dark(cx: &mut TestAppContext) -> bool {
    cx.update(|cx| cx.theme().is_dark())
}

#[gpui::test]
fn the_last_appearance_stays_while_an_old_takod_runs(cx: &mut TestAppContext) {
    let memory = FakeMemory::with("dark");
    let _harness = start(&memory, old_takod(), cx);
    assert!(is_dark(cx));
    assert_eq!(memory.last().as_deref(), Some("dark"));
}

#[gpui::test]
fn with_nothing_kept_an_old_takod_leaves_tako_like_macos(cx: &mut TestAppContext) {
    let _harness = start(&FakeMemory::default(), old_takod(), cx);
    assert!(!is_dark(cx));
}

#[gpui::test]
fn settings_win_over_the_last_appearance(cx: &mut TestAppContext) {
    let memory = FakeMemory::with("dark");
    let takod = FakeTakod::new();
    takod.set_settings_file(appearance_file("light"));
    let _harness = start(&memory, takod, cx);
    assert!(!is_dark(cx));
    assert_eq!(memory.last().as_deref(), Some("light"));
}

#[gpui::test]
fn no_setting_replaces_the_last_appearance_too(cx: &mut TestAppContext) {
    let memory = FakeMemory::with("dark");
    let _harness = start(&memory, FakeTakod::new(), cx);
    assert!(!is_dark(cx));
    assert_eq!(memory.last().as_deref(), Some("system"));
}

#[gpui::test]
fn the_view_menu_keeps_what_you_pick(cx: &mut TestAppContext) {
    let memory = FakeMemory::default();
    let harness = start(&memory, old_takod(), cx);
    let window = harness.window(cx);
    cx.dispatch_action(window.into(), UseDarkAppearance);
    cx.run_until_parked();
    assert_eq!(memory.last().as_deref(), Some("dark"));
    cx.dispatch_action(window.into(), UseLightAppearance);
    cx.run_until_parked();
    assert_eq!(memory.last().as_deref(), Some("light"));
}
