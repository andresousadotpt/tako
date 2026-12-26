use std::sync::Mutex;

use gpui::Keystroke;
use tako_protocol::storage::FileError;

use super::*;
use crate::install_cli::{self, CommandLink, InstallError, Installed};
use crate::settings_page::{SettingsPage, sections::Section, values::Picker};

const GENERAL: &str = "repos-and-settings/28-general.png";
const EDITOR: &str = "code-intelligence/161-settings-editor.png";
const LOOPS: &str = "repos-and-settings/30-loops-and-learning.png";
const STATES: &str = "repos-and-settings/219-settings-states.png";

struct Command {
    is_there: bool,
    answer: Mutex<Option<InstallError>>,
}

impl CommandLink for Command {
    fn is_there(&self) -> bool {
        self.is_there
    }

    fn make(&self) -> Result<Installed, InstallError> {
        let error = self.answer.lock().ok().and_then(|mut answer| answer.take());
        error.map_or(Ok(Installed::Now), Err)
    }
}

type Change = fn(&mut SettingsPage, &mut Window, &mut Context<SettingsPage>);

#[derive(Clone)]
struct Look {
    name: &'static str,
    mockup: &'static str,
    settings: Value,
    has_the_command: bool,
    refusal: Option<Refusal>,
    prepare: fn(&FakeTakod),
    change: Change,
    keys: &'static str,
}

impl Look {
    fn of(name: &'static str) -> Look {
        Look {
            name,
            mockup: STATES,
            settings: json!({}),
            has_the_command: true,
            refusal: None,
            prepare: |_| {},
            change: |_, _, _| {},
            keys: "",
        }
    }
}

fn render_look(mode: ThemeMode, look: &Look) -> Picture {
    let mut cx = headless_app();
    let takod = sample_takod();
    let mut settings = appearance_setting(mode);
    settings.extend(look.settings.as_object().cloned().unwrap_or_default());
    takod.set_settings_file(settings);
    (look.prepare)(&takod);
    let command = Command {
        is_there: look.has_the_command,
        answer: Mutex::new(Some(InstallError::Failed(
            "/usr/local/bin is read-only".to_string(),
        ))),
    };
    let host = Rc::new(FakeHost::default());
    host.refuses.set(look.refusal);
    cx.update(|cx| {
        install_cli::use_link(Arc::new(command), cx);
        shortcut::start(host, cx);
    });
    let connector = Arc::new(FakeConnector::new(takod, true));
    let window = open_workspace(connector, &mut cx);
    let change = look.change;
    change_workspace(window, &mut cx, move |workspace, window, cx| {
        workspace.open_settings(None, window, cx);
        workspace
            .settings_page()
            .update(cx, |page, cx| change(page, window, cx));
    });
    for keys in look.keys.split_whitespace() {
        let keys = Keystroke::parse(keys).expect("the keystroke doesn't parse");
        cx.update_window(window.into(), |_, window, cx| {
            window.dispatch_keystroke(keys, cx)
        })
        .expect("can't press the key");
        cx.run_until_parked();
    }
    picture_of(&mut cx, window.into())
}

fn preview(look: Look) {
    let light = render_look(ThemeMode::Light, &look);
    let dark = render_look(ThemeMode::Dark, &look);
    write_pictures(look.name, look.mockup, &light, &dark, &output_folder());
}

fn no_space(takod: &FakeTakod) {
    takod.fail_next_setting_with(RpcError::internal("No space left on device"));
}

fn broken_file(takod: &FakeTakod) {
    takod.break_settings_file(Some(FileError {
        path: PathBuf::from("/Users/example/.tako/settings.yaml"),
        line: Some(4),
        column: None,
        message: "a tab can't start a line".to_string(),
    }));
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn settings_screens() {
    preview(Look {
        mockup: GENERAL,
        settings: json!({"syntax_theme": {"dark": "Catppuccin Mocha"}}),
        ..Look::of("28-general")
    });
    preview(Look {
        mockup: EDITOR,
        change: |page, window, cx| page.open_picker(Picker::Completion, window, cx),
        ..Look::of("161-completion-menu")
    });
    preview(Look {
        mockup: LOOPS,
        change: |page, window, cx| page.pick_section(Section::LoopsAndLearning, window, cx),
        ..Look::of("30-loops-and-learning")
    });
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn settings_menu_screens() {
    preview(Look {
        change: |page, window, cx| page.open_picker(Picker::UiFont, window, cx),
        keys: "h e l v",
        ..Look::of("219-font-menu")
    });
    preview(Look {
        change: |page, window, cx| page.open_picker(Picker::CodeFont, window, cx),
        ..Look::of("219-font-menu-all")
    });
    preview(Look {
        change: |page, window, cx| page.open_shortcut_menu(window, cx),
        keys: "down",
        ..Look::of("219-shortcut-menu")
    });
    preview(Look {
        change: |page, window, cx| page.record_a_shortcut(window, cx),
        ..Look::of("219-recording")
    });
    preview(Look {
        settings: json!({"open_from_any_app": "ctrl-space"}),
        refusal: Some(Refusal::AnotherAppHasIt),
        ..Look::of("219-shortcut-taken")
    });
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn settings_search_screens() {
    preview(Look {
        change: |page, window, cx| page.search_for("hints", window, cx),
        ..Look::of("219-search")
    });
    preview(Look {
        change: |page, window, cx| page.search_for("wifi", window, cx),
        ..Look::of("219-no-match")
    });
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn settings_problem_screens() {
    preview(Look {
        has_the_command: false,
        ..Look::of("219-no-command")
    });
    preview(Look {
        has_the_command: false,
        change: |page, _, cx| page.install_the_tako_command(cx),
        ..Look::of("219-install-failed")
    });
    preview(Look {
        prepare: no_space,
        change: |page, _, cx| page.change(Picker::Completion.key(), json!("off"), cx),
        ..Look::of("219-not-saved")
    });
    preview(Look {
        settings: json!({
            "completion": "sometimes",
            "ui_font": "Comic Mono",
            "syntax_theme": {"light": "Neon"},
        }),
        ..Look::of("219-cant-read")
    });
    preview(Look {
        prepare: broken_file,
        ..Look::of("219-broken-file")
    });
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn settings_in_the_palette_screen() {
    let screen = Screen {
        palette: Some("learning"),
        ..Screen::session()
    };
    preview_screen("219-palette", STATES, screen);
}
