use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::Mutex;

use global_hotkey::hotkey::{Code, HotKey, Modifiers as Held};
use gpui::{TestAppContext, VisualTestContext};
use gpui_component::ActiveTheme;
use serde_json::{Map, Value, json};
use tako_protocol::storage::FileError;
use tako_protocol::{RpcError, code, method};
use tako_testkit::FakeTakod;

use super::buttons::{opens_and_closes, press};
use super::shortcut::{give_tako_shortcuts, press_the_shortcut};
use super::{Harness, appearance_file, session};
use crate::connection::Connection;
use crate::install_cli::{self, CommandLink, InstallError, Installed};
use crate::shell;
use crate::shortcut::fake::FakeHost;
use crate::shortcut::host::Refusal;
use crate::tako_home;
use crate::workspace::Selection;

const HOME: &str = "/Users/example/.tako";

fn file(settings: Value) -> Map<String, Value> {
    settings.as_object().cloned().unwrap_or_default()
}

fn open_with(settings: Value, cx: &mut TestAppContext) -> Harness {
    let takod = FakeTakod::new();
    takod.set_settings_file(file(settings));
    let harness = Harness::start_with(cx, takod, true);
    harness.click("open-settings", cx);
    harness
}

fn open(cx: &mut TestAppContext) -> Harness {
    open_with(json!({}), cx)
}

fn change_the_file(harness: &Harness, settings: Value, cx: &mut TestAppContext) {
    let settings = file(settings);
    let keys: Vec<Vec<String>> = settings.keys().map(|name| vec![name.clone()]).collect();
    harness.takod.set_settings_file(settings);
    harness
        .takod
        .notify_app(method::SETTINGS_CHANGED, Some(json!({"keys": keys})));
    cx.run_until_parked();
}

fn type_text(harness: &Harness, text: &str, cx: &mut TestAppContext) {
    let mut window = VisualTestContext::from_window(harness.window(cx).into(), cx);
    window.simulate_input(text);
    cx.run_until_parked();
}

fn is_dark(cx: &mut TestAppContext) -> bool {
    cx.update(|cx| cx.theme().is_dark())
}

fn read<T>(cx: &mut TestAppContext, read: impl FnOnce(&Connection) -> T) -> T {
    cx.update(|cx| read(shell::connection(cx).read(cx)))
}

fn last_write(harness: &Harness) -> Option<(Vec<String>, Value, Value)> {
    let write = harness.takod.settings_writes().pop()?;
    Some((write.key, write.value, write.shown))
}

fn written(key: &[&str], value: Value, shown: Value) -> Option<(Vec<String>, Value, Value)> {
    let key = key.iter().map(|name| name.to_string()).collect();
    Some((key, value, shown))
}

#[gpui::test]
fn the_gear_and_command_comma_open_settings(cx: &mut TestAppContext) {
    let harness = open(cx);
    assert_eq!(harness.selection(cx), Selection::Settings);
    assert!(harness.is_on_screen("setting-appearance", cx));
    harness.click("page-notes", cx);
    assert!(!harness.is_on_screen("settings-page", cx));
    press(&harness, "cmd-,", cx);
    assert_eq!(harness.selection(cx), Selection::Settings);
}

#[gpui::test]
fn settings_opens_with_no_window(cx: &mut TestAppContext) {
    let harness = open(cx);
    let window = harness.window(cx);
    window
        .update(cx, |_, window, _| window.remove_window())
        .unwrap();
    cx.run_until_parked();
    cx.update(shell::open_settings);
    cx.run_until_parked();
    assert_eq!(harness.selection(cx), Selection::Settings);
}

fn search(harness: &Harness, text: &str, cx: &mut TestAppContext) {
    harness.click("settings-search", cx);
    type_text(harness, text, cx);
}

#[gpui::test]
fn a_picked_picture_shows_at_once_and_goes_to_the_file(cx: &mut TestAppContext) {
    let harness = open_with(json!({"appearance": "light"}), cx);
    assert!(harness.is_on_screen("pick-appearance-1-picked", cx));
    harness.click("pick-appearance-Dark", cx);
    assert!(is_dark(cx));
    assert!(harness.is_on_screen("pick-appearance-2-picked", cx));
    assert!(harness.is_on_screen("pick-appearance-1-not-picked", cx));
    let dark = written(&["appearance"], json!("dark"), json!("light"));
    assert_eq!(last_write(&harness), dark);
}

#[gpui::test]
fn the_arrow_keys_move_between_pictures_and_space_picks(cx: &mut TestAppContext) {
    let harness = open_with(json!({"appearance": "light"}), cx);
    search(&harness, "appearance", cx);
    press(&harness, "tab", cx);
    while !harness.is_on_screen("pick-appearance-1-focused", cx) {
        press(&harness, "tab", cx);
    }
    press(&harness, "right", cx);
    assert!(harness.is_on_screen("pick-appearance-2-focused", cx));
    assert_eq!(last_write(&harness), None);
    press(&harness, "right", cx);
    assert!(harness.is_on_screen("pick-appearance-0-focused", cx));
    press(&harness, "left space", cx);
    let dark = written(&["appearance"], json!("dark"), json!("light"));
    assert_eq!(last_write(&harness), dark);
}

#[gpui::test]
fn tab_stops_once_in_a_row_of_pictures(cx: &mut TestAppContext) {
    let harness = open(cx);
    search(&harness, "appearance", cx);
    press(&harness, "tab", cx);
    while !harness.is_on_screen("pick-appearance-0-focused", cx) {
        press(&harness, "tab", cx);
    }
    press(&harness, "tab", cx);
    assert!(!harness.is_on_screen("pick-appearance-0-focused", cx));
    assert!(!harness.is_on_screen("pick-appearance-1-focused", cx));
}

#[gpui::test]
fn the_arrow_keys_pick_in_a_menu_and_escape_closes_it(cx: &mut TestAppContext) {
    let harness = open(cx);
    harness.click("pick-shortcut", cx);
    press(&harness, "escape", cx);
    assert!(!harness.is_on_screen("choice-menu", cx));
    assert_eq!(last_write(&harness), None);
    harness.click("pick-shortcut", cx);
    press(&harness, "down down enter", cx);
    let off = written(&["open_from_any_app"], json!("off"), Value::Null);
    assert_eq!(last_write(&harness), off);
}

#[gpui::test]
fn a_second_click_closes_the_menu(cx: &mut TestAppContext) {
    let harness = open(cx);
    for button in ["pick-ui-font", "pick-shortcut"] {
        opens_and_closes(&harness, button, "choice-menu", cx);
    }
}

#[gpui::test]
fn each_syntax_theme_has_its_own_key(cx: &mut TestAppContext) {
    let harness = open_with(json!({"syntax_theme": {"light": "tako"}}), cx);
    search(&harness, "syntax theme", cx);
    harness.click("pick-dark-syntax-theme-GitHub", cx);
    let github = written(&["syntax_theme", "dark"], json!("GitHub"), Value::Null);
    assert_eq!(last_write(&harness), github);
    let now = read(cx, |connection| {
        connection
            .setting(&vec!["syntax_theme".to_string()])
            .cloned()
    });
    assert_eq!(now, Some(json!({"light": "tako", "dark": "GitHub"})));
}

#[gpui::test]
fn a_theme_that_is_gone_leaves_nothing_picked(cx: &mut TestAppContext) {
    let harness = open_with(json!({"syntax_theme": {"light": "Neon"}}), cx);
    assert!(harness.is_on_screen("setting-light-syntax-theme-problem", cx));
    assert!(!harness.is_on_screen("setting-dark-syntax-theme-problem", cx));
    assert!(harness.is_on_screen("pick-light-syntax-theme-0-not-picked", cx));
    assert!(harness.is_on_screen("pick-dark-syntax-theme-0-picked", cx));
}

#[gpui::test]
fn off_and_on_go_to_the_file(cx: &mut TestAppContext) {
    let harness = open(cx);
    harness.click("settings-loops-and-learning", cx);
    assert!(!harness.is_on_screen("setting-appearance", cx));
    assert!(harness.is_on_screen("pick-ghost-prediction-1-picked", cx));
    harness.click("pick-ghost-prediction-Off", cx);
    let off = written(&["ghost_prediction"], json!(false), Value::Null);
    assert_eq!(last_write(&harness), off);
    assert!(harness.is_on_screen("pick-flash-rounds-1-picked", cx));
    harness.click("pick-flash-rounds-Off", cx);
    let off = written(&["flash_rounds"], json!(false), Value::Null);
    assert_eq!(last_write(&harness), off);
    assert!(harness.is_on_screen("pick-no-ai-drills-0-picked", cx));
    harness.click("pick-no-ai-drills-On", cx);
    let on = written(&["no_ai_drills"], json!(true), Value::Null);
    assert_eq!(last_write(&harness), on);
    search(&harness, "inlay", cx);
    harness.click("pick-inlay-hints-On", cx);
    let on = written(&["inlay_hints"], json!(true), Value::Null);
    assert_eq!(last_write(&harness), on);
}

#[gpui::test]
fn practice_in_the_menu_bar_is_on_until_you_pick_off(cx: &mut TestAppContext) {
    let harness = open(cx);
    assert!(harness.is_on_screen("pick-menu-bar-practice-1-picked", cx));
    harness.click("pick-menu-bar-practice-Off", cx);
    let off = written(&["menu_bar_practice"], json!(false), Value::Null);
    assert_eq!(last_write(&harness), off);
    assert!(harness.is_on_screen("pick-menu-bar-practice-0-picked", cx));
}

#[gpui::test]
fn a_section_that_isnt_built_cant_be_opened(cx: &mut TestAppContext) {
    let harness = open(cx);
    harness.click("settings-sharing", cx);
    assert!(harness.is_on_screen("setting-appearance", cx));
}

#[gpui::test]
fn a_search_looks_in_every_section(cx: &mut TestAppContext) {
    let harness = open(cx);
    search(&harness, "hints", cx);
    assert!(harness.is_on_screen("setting-inlay-hints", cx));
    assert!(harness.is_on_screen("setting-ghost-prediction", cx));
    assert!(!harness.is_on_screen("setting-appearance", cx));
    assert!(!harness.is_on_screen("settings-sharing", cx));
    type_text(&harness, " wifi", cx);
    assert!(harness.is_on_screen("no-setting-matches", cx));
}

#[gpui::test]
fn a_value_tako_cant_read_says_so_until_you_pick_one(cx: &mut TestAppContext) {
    let harness = open_with(json!({"completion": "sometimes"}), cx);
    assert!(harness.is_on_screen("setting-completion-problem", cx));
    search(&harness, "completion", cx);
    harness.click("pick-completion-Off", cx);
    assert!(!harness.is_on_screen("setting-completion-problem", cx));
    let off = written(&["completion"], json!("off"), json!("sometimes"));
    assert_eq!(last_write(&harness), off);
}

#[gpui::test]
fn a_change_in_the_file_shows(cx: &mut TestAppContext) {
    let harness = open(cx);
    change_the_file(&harness, json!({"inlay_hints": "maybe"}), cx);
    assert!(harness.is_on_screen("setting-inlay-hints-problem", cx));
    change_the_file(&harness, json!({"inlay_hints": "on"}), cx);
    assert!(!harness.is_on_screen("setting-inlay-hints-problem", cx));
}

#[gpui::test]
fn a_failed_save_brings_the_old_value_back(cx: &mut TestAppContext) {
    let harness = open(cx);
    let full = RpcError::internal("No space left on device");
    harness.takod.fail_next_setting_with(full);
    harness.click("pick-appearance-Dark", cx);
    assert!(harness.is_on_screen("setting-appearance-failure", cx));
    assert!(!is_dark(cx));
    let why = read(cx, |connection| {
        connection
            .why_not_saved(&vec!["appearance".to_string()])
            .map(str::to_string)
    });
    assert_eq!(why.as_deref(), Some("No space left on device"));
    harness.click("pick-appearance-Dark", cx);
    assert!(!harness.is_on_screen("setting-appearance-failure", cx));
    assert!(is_dark(cx));
}

#[gpui::test]
fn a_value_that_changed_in_the_file_wins(cx: &mut TestAppContext) {
    let harness = open(cx);
    harness.takod.set_settings_file(appearance_file("dark"));
    let changed = RpcError::new(code::SETTINGS_CONFLICT, "Changed in the file.");
    harness.takod.fail_next_setting_with(changed);
    harness.click("pick-appearance-Light", cx);
    assert!(is_dark(cx));
    assert!(!harness.is_on_screen("setting-appearance-failure", cx));
}

#[gpui::test]
fn a_broken_file_turns_every_control_off(cx: &mut TestAppContext) {
    cx.update(|cx| tako_home::is_in(PathBuf::from(HOME), cx));
    let harness = open(cx);
    let error = FileError {
        path: PathBuf::from(HOME).join("settings.yaml"),
        line: Some(4),
        column: None,
        message: "a tab can't start a line".to_string(),
    };
    harness.takod.break_settings_file(Some(error.clone()));
    harness
        .takod
        .notify_app(method::FILE_FAILED, serde_json::to_value(&error).ok());
    cx.run_until_parked();
    assert!(harness.is_on_screen("settings-file-broken", cx));
    harness.click("pick-ui-font", cx);
    assert!(!harness.is_on_screen("choice-menu", cx));
    harness.click("pick-appearance-Dark", cx);
    assert_eq!(last_write(&harness), None);

    harness.click("open-settings-file", cx);
    let opened = PathBuf::from(HOME).join("settings.yaml");
    assert_eq!(cx.opened_path(), Some(opened));
    harness.click("ask-about-settings", cx);
    assert_eq!(harness.calls_to(method::ERROR_ASK), 1);

    harness.takod.break_settings_file(None);
    change_the_file(&harness, json!({"loops": {}}), cx);
    assert!(!harness.is_on_screen("settings-file-broken", cx));
}

#[gpui::test]
fn with_takod_down_the_controls_are_off(cx: &mut TestAppContext) {
    let harness = Harness::start_with(cx, FakeTakod::new(), false);
    harness.click("open-settings", cx);
    harness.click("pick-ui-font", cx);
    assert!(!harness.is_on_screen("choice-menu", cx));
}

fn open_with_shortcuts(settings: Value, cx: &mut TestAppContext) -> (Harness, Rc<FakeHost>) {
    let host = Rc::new(FakeHost::default());
    give_tako_shortcuts(&host, cx);
    (open_with(settings, cx), host)
}

fn record(harness: &Harness, cx: &mut TestAppContext) {
    harness.click("pick-shortcut", cx);
    harness.click("choice-Record a shortcut…", cx);
}

fn with_space(held: Held) -> HotKey {
    HotKey::new(Some(held), Code::Space)
}

#[gpui::test]
fn you_record_a_shortcut(cx: &mut TestAppContext) {
    let (harness, host) = open_with_shortcuts(json!({}), cx);
    record(&harness, cx);
    assert!(harness.is_on_screen("press-the-keys", cx));
    assert!(host.registered.borrow().is_empty());
    press(&harness, "a", cx);
    assert!(harness.is_on_screen("press-the-keys", cx));
    press(&harness, "ctrl-space", cx);
    assert!(!harness.is_on_screen("press-the-keys", cx));
    assert_eq!(*host.registered.borrow(), [with_space(Held::CONTROL)]);
    let recorded = written(&["open_from_any_app"], json!("ctrl-space"), Value::Null);
    assert_eq!(last_write(&harness), recorded);
}

#[gpui::test]
fn a_recorded_command_shortcut_doesnt_run_its_action(cx: &mut TestAppContext) {
    let (harness, host) = open_with_shortcuts(json!({}), cx);
    record(&harness, cx);
    press(&harness, "cmd-k", cx);
    assert!(!harness.is_on_screen("command-palette", cx));
    let command_k = HotKey::new(Some(Held::META), Code::KeyK);
    assert_eq!(*host.registered.borrow(), [command_k]);
}

#[gpui::test]
fn the_old_shortcut_comes_back_when_you_stop(cx: &mut TestAppContext) {
    let (harness, host) = open_with_shortcuts(json!({}), cx);
    record(&harness, cx);
    press(&harness, "escape", cx);
    assert!(!harness.is_on_screen("press-the-keys", cx));
    assert_eq!(*host.registered.borrow(), [with_space(Held::ALT)]);

    record(&harness, cx);
    harness.click("page-notes", cx);
    assert_eq!(*host.registered.borrow(), [with_space(Held::ALT)]);

    harness.click("open-settings", cx);
    record(&harness, cx);
    harness
        .window(cx)
        .update(cx, |_, window, _| window.remove_window())
        .unwrap();
    cx.run_until_parked();
    assert_eq!(*host.registered.borrow(), [with_space(Held::ALT)]);
    assert_eq!(last_write(&harness), None);
}

#[gpui::test]
fn a_change_in_the_file_leaves_the_recording_alone(cx: &mut TestAppContext) {
    let (harness, host) = open_with_shortcuts(json!({}), cx);
    record(&harness, cx);
    change_the_file(&harness, json!({"open_from_any_app": "ctrl-alt-t"}), cx);
    assert!(host.registered.borrow().is_empty());
}

#[gpui::test]
fn a_taken_shortcut_says_to_pick_another_one(cx: &mut TestAppContext) {
    let (harness, host) = open_with_shortcuts(json!({}), cx);
    host.refuses.set(Some(Refusal::AnotherAppHasIt));
    record(&harness, cx);
    press(&harness, "ctrl-space", cx);
    assert!(harness.is_on_screen("setting-open-from-any-app-problem", cx));
}

#[gpui::test]
fn change_shortcut_works_from_the_panel(cx: &mut TestAppContext) {
    let (harness, host) = open_with_shortcuts(json!({}), cx);
    harness.click("settings-loops-and-learning", cx);
    press_the_shortcut(&host, cx);
    harness.click("change-shortcut", cx);
    assert!(harness.is_on_screen("setting-open-from-any-app", cx));
}

#[gpui::test]
fn the_palette_opens_a_section(cx: &mut TestAppContext) {
    let takod = FakeTakod::new();
    takod.set_sessions(vec![session("1", "/Users/example/repos/api")]);
    let harness = Harness::start_with(cx, takod, true);
    press(&harness, "cmd-k", cx);
    type_text(&harness, "loops and learning", cx);
    harness.click("palette-settings-loops-and-learning", cx);
    assert!(harness.is_on_screen("setting-ghost-prediction", cx));
}

struct FakeLink(Mutex<Vec<Result<Installed, InstallError>>>);

impl CommandLink for FakeLink {
    fn is_there(&self) -> bool {
        self.0.lock().unwrap().is_empty()
    }

    fn make(&self) -> Result<Installed, InstallError> {
        self.0.lock().unwrap().remove(0)
    }
}

fn links(answers: Vec<Result<Installed, InstallError>>, cx: &mut TestAppContext) {
    let link = Arc::new(FakeLink(Mutex::new(answers)));
    cx.update(|cx| install_cli::use_link(link, cx));
}

#[gpui::test]
fn the_tako_command_that_is_there_has_no_button(cx: &mut TestAppContext) {
    links(Vec::new(), cx);
    let harness = open(cx);
    assert!(harness.is_on_screen("tako-command-installed", cx));
    assert!(!harness.is_on_screen("install-tako-command", cx));
}

#[gpui::test]
fn you_install_the_tako_command(cx: &mut TestAppContext) {
    let refused = InstallError::Failed("/usr/local/bin is read-only".to_string());
    let answers = vec![
        Err(InstallError::Canceled),
        Err(refused),
        Ok(Installed::Now),
    ];
    links(answers, cx);
    let harness = open(cx);
    search(&harness, "terminal cli", cx);
    harness.click("install-tako-command", cx);
    assert!(!harness.is_on_screen("setting-tako-command-failure", cx));
    harness.click("install-tako-command", cx);
    assert!(harness.is_on_screen("setting-tako-command-failure", cx));
    harness.click("install-tako-command", cx);
    assert!(harness.is_on_screen("tako-command-installed", cx));
}
