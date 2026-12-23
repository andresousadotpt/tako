use std::path::PathBuf;
use std::rc::Rc;

use global_hotkey::hotkey::{Code, HotKey, Modifiers as Held};
use gpui::{TestAppContext, VisualTestContext};
use serde_json::{Map, Value, json};
use tako_protocol::method;
use tako_testkit::FakeTakod;

use super::Harness;
use crate::link_state::LinkState;
use crate::shell;
use crate::shortcut::fake::FakeHost;
use crate::shortcut::host::Refusal;
use crate::shortcut::{self, SETTING};

const HOME: &str = "/Users/example/.tako";

fn option_space() -> HotKey {
    HotKey::new(Some(Held::ALT), Code::Space)
}

fn control_option_t() -> HotKey {
    HotKey::new(Some(Held::CONTROL | Held::ALT), Code::KeyT)
}

fn settings(value: Value) -> Map<String, Value> {
    Map::from_iter([(SETTING.to_string(), value)])
}

pub fn give_tako_shortcuts(host: &Rc<FakeHost>, cx: &mut TestAppContext) {
    cx.update(|cx| shortcut::start(Rc::clone(host), PathBuf::from(HOME), cx));
}

pub fn press_the_shortcut(host: &FakeHost, cx: &mut TestAppContext) {
    let held = host.registered.borrow().first().copied();
    let id = held.expect("tako holds no shortcut").id();
    cx.update(|cx| shortcut::pressed(id, cx));
    cx.run_until_parked();
}

fn start(value: Value, cx: &mut TestAppContext) -> (Harness, Rc<FakeHost>) {
    let host = Rc::new(FakeHost::default());
    let takod = FakeTakod::new();
    takod.set_settings_file(settings(value));
    give_tako_shortcuts(&host, cx);
    (Harness::start_with(cx, takod, true), host)
}

fn change_the_setting(harness: &Harness, value: Value, cx: &mut TestAppContext) {
    harness.takod.set_settings_file(settings(value));
    let changed = Some(json!({"keys": [[SETTING]]}));
    harness.takod.notify_app(method::SETTINGS_CHANGED, changed);
    cx.run_until_parked();
}

fn note(harness: &Harness, cx: &mut TestAppContext) -> Option<String> {
    harness
        .window(cx)
        .read_with(cx, |workspace, cx| {
            let palette = workspace.palette().expect("the palette isn't open");
            palette.read(cx).shortcut_note(cx)
        })
        .unwrap()
}

fn open_the_palette(harness: &Harness, cx: &mut TestAppContext) {
    let window = harness.window(cx);
    cx.simulate_keystrokes(window.into(), "cmd-k");
    cx.run_until_parked();
}

fn close_the_palette(harness: &Harness, cx: &mut TestAppContext) {
    let window = harness.window(cx);
    cx.simulate_keystrokes(window.into(), "escape");
    cx.run_until_parked();
}

#[gpui::test]
fn with_no_setting_tako_registers_option_space(cx: &mut TestAppContext) {
    let (_harness, host) = start(Value::Null, cx);
    assert_eq!(*host.registered.borrow(), [option_space()]);
}

#[gpui::test]
fn your_own_shortcut_is_the_only_one_tako_asks_for(cx: &mut TestAppContext) {
    let (_harness, host) = start(json!("ctrl-alt-t"), cx);
    assert_eq!(*host.registered.borrow(), [control_option_t()]);
    assert_eq!(host.asked.get(), 1);
}

#[gpui::test]
fn off_registers_nothing(cx: &mut TestAppContext) {
    let (harness, host) = start(json!("off"), cx);
    assert_eq!(host.asked.get(), 0);
    change_the_setting(&harness, Value::Null, cx);
    assert_eq!(*host.registered.borrow(), [option_space()]);
    change_the_setting(&harness, json!("off"), cx);
    assert_eq!(*host.registered.borrow(), []);
}

#[gpui::test]
fn a_new_shortcut_takes_the_place_of_the_old_one(cx: &mut TestAppContext) {
    let (harness, host) = start(Value::Null, cx);
    change_the_setting(&harness, json!("ctrl-alt-t"), cx);
    assert_eq!(*host.registered.borrow(), [control_option_t()]);
}

#[gpui::test]
fn another_setting_leaves_the_shortcut_alone(cx: &mut TestAppContext) {
    let (harness, host) = start(Value::Null, cx);
    let changed = Some(json!({"keys": [["appearance"]]}));
    harness.takod.notify_app(method::SETTINGS_CHANGED, changed);
    cx.run_until_parked();
    assert_eq!(host.asked.get(), 1);
}

#[gpui::test]
fn a_value_tako_cant_read_counts_as_the_default(cx: &mut TestAppContext) {
    let (_harness, host) = start(json!("space"), cx);
    assert_eq!(*host.registered.borrow(), [option_space()]);
}

#[gpui::test]
fn with_takod_down_tako_registers_the_default(cx: &mut TestAppContext) {
    let host = Rc::new(FakeHost::default());
    give_tako_shortcuts(&host, cx);
    let harness = Harness::start_with(cx, FakeTakod::new(), false);
    assert_eq!(host.asked.get(), 0);
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(120));
    cx.run_until_parked();
    assert_eq!(harness.state(cx), LinkState::NotStarted);
    assert_eq!(*host.registered.borrow(), [option_space()]);
}

#[gpui::test]
fn the_first_palette_says_once_that_the_shortcut_opens_tako(cx: &mut TestAppContext) {
    let (harness, _host) = start(Value::Null, cx);
    open_the_palette(&harness, cx);
    assert_eq!(
        note(&harness, cx).as_deref(),
        Some("⌥ Space now opens tako.")
    );
    assert!(harness.is_on_screen("change-shortcut", cx));
    close_the_palette(&harness, cx);
    open_the_palette(&harness, cx);
    assert_eq!(note(&harness, cx), None);
    assert!(!harness.is_on_screen("change-shortcut", cx));
}

#[gpui::test]
fn turned_off_there_is_nothing_to_say(cx: &mut TestAppContext) {
    let (harness, host) = start(json!("off"), cx);
    open_the_palette(&harness, cx);
    assert_eq!(note(&harness, cx), None);
    assert!(!host.said_it_opens_tako.get());
}

#[gpui::test]
fn turning_it_off_takes_the_first_note_away(cx: &mut TestAppContext) {
    let (harness, _host) = start(Value::Null, cx);
    open_the_palette(&harness, cx);
    change_the_setting(&harness, json!("off"), cx);
    assert_eq!(note(&harness, cx), None);
}

#[gpui::test]
fn the_footer_says_why_the_shortcut_doesnt_work(cx: &mut TestAppContext) {
    let refusals = [
        (Refusal::AnotherAppHasIt, "Another app uses ⌥ Space."),
        (Refusal::MacOs, "macOS refused ⌥ Space."),
    ];
    let (harness, host) = start(json!("off"), cx);
    open_the_palette(&harness, cx);
    for (refusal, says) in refusals {
        host.refuses.set(Some(refusal));
        change_the_setting(&harness, Value::Null, cx);
        assert_eq!(note(&harness, cx).as_deref(), Some(says));
    }
    host.refuses.set(None);
    change_the_setting(&harness, Value::Null, cx);
    assert_eq!(*host.registered.borrow(), [option_space()]);
    assert_eq!(note(&harness, cx), None);
}

#[gpui::test]
fn change_shortcut_opens_the_settings_file(cx: &mut TestAppContext) {
    let (harness, _host) = start(Value::Null, cx);
    open_the_palette(&harness, cx);
    harness.click("change-shortcut", cx);
    assert_eq!(
        cx.opened_path(),
        Some(PathBuf::from("/Users/example/.tako/settings.yaml"))
    );
    assert!(!harness.is_on_screen("command-palette", cx));
}

#[gpui::test]
fn the_shortcut_tako_gave_back_does_nothing(cx: &mut TestAppContext) {
    let (harness, _host) = start(Value::Null, cx);
    for setting in ["ctrl-alt-t", "off"] {
        change_the_setting(&harness, json!(setting), cx);
        cx.update(|cx| shortcut::pressed(option_space().id(), cx));
        cx.run_until_parked();
        assert!(!harness.is_on_screen("command-palette", cx), "{setting}");
    }
}

#[gpui::test]
fn in_tako_the_shortcut_opens_and_closes_the_overlay(cx: &mut TestAppContext) {
    let (harness, host) = start(Value::Null, cx);
    press_the_shortcut(&host, cx);
    assert!(harness.is_on_screen("palette-overlay", cx));
    assert!(cx.update(|cx| shell::panel(cx)).is_none());
    press_the_shortcut(&host, cx);
    assert!(!harness.is_on_screen("palette-overlay", cx));
}

pub fn use_another_app(harness: &Harness, cx: &mut TestAppContext) {
    let window = harness.window(cx);
    VisualTestContext::from_window(window.into(), cx).deactivate_window();
    cx.run_until_parked();
}
