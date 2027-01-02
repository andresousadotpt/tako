use std::fs::{self, File};
use std::path::Path;
use std::sync::Mutex;

use gpui::{InputEvent, Keystroke, MouseMoveEvent};
use tako_crash::CrashReport;
use tako_protocol::Takod;
use tako_protocol::storage::FileError;

use super::*;
use crate::crash_question::{self, LastAsked};
use crate::install_cli::{self, CommandLink, InstallError, Installed};
use crate::settings_page::{SettingsPage, sections::Section, values::FontPicker, values::Picker};
use crate::tako_home;
use crate::theme;

const GENERAL: &str = "repos-and-settings/222-general-pictures.png";
const PICTURES: &str = "repos-and-settings/223-pictures-states.png";
const STATES: &str = "repos-and-settings/219-settings-states.png";
const LIBRARY: &str = "repos-and-settings/220-knowledge-library-states.png";
const BY_MEANING: &str = "repos-and-settings/225-search-by-meaning.png";
const MENU_BAR_PRACTICE: &str = "repos-and-settings/279-menu-bar-practice.png";
const TOKEN_USE: &str = "build-your-own/235-token-use.png";
const PRIVACY: &str = "repos-and-settings/224-privacy-and-data-pictures.png";
const PRIVACY_STATES: &str = "repos-and-settings/221-privacy-and-data-states.png";
const NO_AI_DRILLS: &str = "repos-and-settings/262-no-ai-drills.png";
const RESET: &str = "repos-and-settings/241-reset-the-learner-model.png";
const MEGABYTE: u64 = 1_000_000;
const WHOLE_PAGE: f32 = 1640.;
const NARROW: f32 = 1164.;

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
    width: f32,
    height: f32,
    settings: Value,
    has_the_command: bool,
    has_your_themes: bool,
    has_files: bool,
    crash: Option<CrashReport>,
    refusal: Option<Refusal>,
    prepare: fn(&FakeTakod, &Path),
    mouse: Option<(f32, f32)>,
    change: Change,
    keys: &'static str,
}

impl Look {
    fn of(name: &'static str) -> Look {
        Look {
            name,
            mockup: STATES,
            width: SCREEN_WIDTH,
            height: SCREEN_HEIGHT,
            settings: json!({}),
            has_the_command: true,
            has_your_themes: false,
            has_files: false,
            crash: None,
            refusal: None,
            prepare: |_, _| {},
            mouse: None,
            change: |_, _, _| {},
            keys: "",
        }
    }

    fn with_pictures(name: &'static str) -> Look {
        Look {
            mockup: PICTURES,
            height: WHOLE_PAGE,
            ..Look::of(name)
        }
    }
}

fn your_themes() -> Value {
    let theme = |name: &str, keyword: &str, function: &str, string: &str| {
        json!({
            "name": name,
            "appearance": "dark",
            "style": {"syntax": {
                "comment": {"color": "#6A9955", "font_style": "italic"},
                "keyword": {"color": keyword},
                "function": {"color": function},
                "string": {"color": string},
            }},
        })
    };
    json!({
        "name": "Mine",
        "author": "you",
        "themes": [
            theme("Midnight", "#F472B6", "#67E8F9", "#FDE68A"),
            theme("Pine", "#34D399", "#A7F3D0", "#FCD34D"),
        ],
    })
}

struct NeverAsked;

impl LastAsked for NeverAsked {
    fn name(&self) -> Option<String> {
        None
    }

    fn keep(&self, _: &str) {}
}

fn fill(home: &Path) {
    for (folder, megabytes) in [
        ("worktrees", 1100),
        ("sessions", 460),
        ("adapters", 290),
        ("notes", 110),
        ("models", 140),
    ] {
        let folder = home.join(folder);
        fs::create_dir_all(&folder).expect("can't make a folder");
        let file = File::create(folder.join("sample")).expect("can't make a file");
        file.set_len(megabytes * MEGABYTE)
            .expect("can't set the size");
    }
}

fn sample_crash() -> CrashReport {
    CrashReport {
        program: "app".to_string(),
        tako_version: "0.4.2".to_string(),
        macos_version: "26.5.1".to_string(),
        time: "2026-12-20T08:00:00Z".to_string(),
        trace: "panicked at crates/app/src/diff_colors.rs:88:14:\nindex out of bounds: the len is 3 but the index is 3\n   0: tako_app::diff_colors::color_of\n   1: tako_app::side_pane::diff::render_line\n".to_string(),
    }
}

fn library_folder(name: &str, home: &Path) -> String {
    let repo = home.join("repos").join(name);
    let folder = if name.starts_with("Documents") {
        std::env::home_dir().expect("no home folder").join(name)
    } else {
        fs::create_dir_all(repo.join(".git")).expect("can't make the repo");
        fs::canonicalize(repo).expect("can't find the repo")
    };
    folder.display().to_string()
}

fn meaning(state: &str, done: u64, total: u64, seconds_left: Option<u64>) -> Value {
    json!({
        "state": state, "done": done, "total": total,
        "seconds_left": seconds_left, "error": null,
    })
}

fn failed_meaning(state: &str, error: &str) -> Value {
    json!({"state": state, "done": 0, "total": 0, "seconds_left": null, "error": error})
}

fn folders_by_meaning(takod: &FakeTakod, home: &Path, folders: &[(&str, u64, Value)]) {
    let ready: Vec<_> = folders
        .iter()
        .map(|(name, files, _)| (*name, "ready", *files, None))
        .collect();
    library(takod, home, &ready);
    let roots: Vec<Value> = folders
        .iter()
        .map(|(name, files, meaning)| {
            json!({
                "root": library_folder(name, home), "kind": "library", "state": "ready",
                "files": files, "total": files, "error": null, "meaning": meaning,
            })
        })
        .collect();
    takod.set_reply(
        method::INDEX_STATUS,
        json!({"rebuilding": false, "roots": roots}),
    );
}

fn one_folder_has_it_on(takod: &FakeTakod, home: &Path) {
    let folders = [
        ("team-handbook", 412, meaning("ready", 900, 900, Some(0))),
        ("Documents/specs", 38, meaning("off", 0, 60, Some(36))),
        ("postgres-docs", 2914, meaning("off", 0, 4000, Some(2400))),
    ];
    folders_by_meaning(takod, home, &folders);
}

fn found_by_words_and_meaning(takod: &FakeTakod, home: &Path) {
    one_folder_has_it_on(takod, home);
    let hit = |folder: &str, file: &str, line: u32, text: &str, by_meaning: bool| {
        json!({
            "path": Path::new(&library_folder(folder, home)).join(file), "start_line": 1, "end_line": 60, "symbol": null,
            "lang": null, "repo": null, "line": line, "text": text, "by_meaning": by_meaning,
        })
    };
    let hits = json!({"hits": [
        hit("team-handbook", "docs/api/limits.md", 42, "Slow down: the server allows 60 writes a minute per device.", false),
        hit("Documents/specs", "sync/retry.md", 7, "Wait twice as long after each 429. The limit resets every minute.", true),
        hit("team-handbook", "docs/ops/load.md", 18, "Shed traffic before the queue is full.", true),
    ]});
    takod.set_reply(method::CODE_SEARCH, hits);
}

fn getting_the_model(takod: &FakeTakod, home: &Path) {
    let folders = [
        (
            "team-handbook",
            412,
            meaning("download", 210_000_000, 624_951_244, None),
        ),
        ("Documents/specs", 38, meaning("waiting", 0, 60, Some(36))),
    ];
    folders_by_meaning(takod, home, &folders);
}

fn reading_a_folder(takod: &FakeTakod, home: &Path) {
    let folders = [
        (
            "team-handbook",
            412,
            meaning("reading", 320, 500, Some(110)),
        ),
        ("Documents/specs", 38, meaning("waiting", 0, 60, Some(36))),
        ("postgres-docs", 2914, meaning("off", 0, 4000, Some(2400))),
    ];
    folders_by_meaning(takod, home, &folders);
}

fn no_model(takod: &FakeTakod, home: &Path) {
    let error = "The connection stopped at 210 of 625 MB.";
    let folders = [
        ("team-handbook", 412, failed_meaning("no_model", error)),
        ("Documents/specs", 38, meaning("off", 0, 60, Some(36))),
    ];
    folders_by_meaning(takod, home, &folders);
}

fn low_power_and_a_stopped_folder(takod: &FakeTakod, home: &Path) {
    let error = "The model stopped while it read docs/big-table.md.";
    let folders = [
        ("team-handbook", 412, meaning("paused", 320, 500, Some(110))),
        ("postgres-docs", 2914, failed_meaning("stopped", error)),
    ];
    folders_by_meaning(takod, home, &folders);
}

fn library(takod: &FakeTakod, home: &Path, roots: &[(&str, &str, u64, Option<&str>)]) {
    let folders: Vec<String> = roots
        .iter()
        .map(|root| library_folder(root.0, home))
        .collect();
    let roots: Vec<Value> = roots
        .iter()
        .map(|(name, state, files, error)| {
            json!({
                "root": library_folder(name, home), "kind": "library", "state": state,
                "files": files, "total": 412, "error": error, "meaning": meaning("off", 0, 60, Some(36)),
            })
        })
        .collect();
    let mut settings = takod
        .get_settings()
        .ok()
        .and_then(|file| file.values.as_object().cloned())
        .unwrap_or_default();
    settings.insert("knowledge_library".to_string(), json!(folders));
    takod.set_settings_file(settings);
    takod.set_reply(
        method::INDEX_STATUS,
        json!({"rebuilding": false, "roots": roots}),
    );
}

fn three_folders(takod: &FakeTakod, home: &Path) {
    library(
        takod,
        home,
        &[
            ("team-handbook", "ready", 412, None),
            ("Documents/specs", "ready", 38, None),
            ("postgres-docs", "indexing", 264, None),
        ],
    );
    let hit = |folder: &str, file: &str, line: u32, text: &str| {
        json!({
            "path": Path::new(&library_folder(folder, home)).join(file), "start_line": 1, "end_line": 60, "symbol": null,
            "lang": null, "repo": null, "line": line, "text": text, "by_meaning": false,
        })
    };
    let hits = json!({"hits": [
        hit(
            "team-handbook",
            "docs/api/limits.md",
            42,
            "…/sync allows 60 writes a minute per device. Over that, the server returns 429 with Retry-After…",
        ),
        hit(
            "Documents/specs",
            "sync/retry.md",
            7,
            "Wait twice as long after each 429. The rate limit resets every minute.",
        ),
    ]});
    takod.set_reply(method::CODE_SEARCH, hits);
}

fn no_hits(takod: &FakeTakod, home: &Path) {
    three_folders(takod, home);
    takod.answer_again(method::CODE_SEARCH);
}

fn no_index(takod: &FakeTakod, home: &Path) {
    three_folders(takod, home);
    takod.fail_with(method::CODE_SEARCH, RpcError::internal("broken"));
}

fn stopped_folders(takod: &FakeTakod, home: &Path) {
    library(
        takod,
        home,
        &[
            ("team-handbook", "ready", 412, None),
            (
                "postgres-docs",
                "stopped",
                0,
                Some("No space left on the disk."),
            ),
            (
                "Documents/old-specs",
                "stopped",
                0,
                Some("The folder isn't there anymore."),
            ),
        ],
    );
}

fn filevault_off_and_a_rebuild(takod: &FakeTakod, _: &Path) {
    takod.set_reply(
        method::FILEVAULT_CHECK,
        json!({"state": "off", "warn": false}),
    );
    takod.set_reply(
        method::INDEX_STATUS,
        json!({"rebuilding": true, "roots": []}),
    );
}

fn render_look(mode: ThemeMode, look: &Look) -> Picture {
    let mut cx = headless_app();
    let takod = sample_takod();
    let home = tempfile::tempdir().expect("can't make a folder");
    let themes = home.path().join("syntax-themes");
    std::fs::create_dir_all(&themes).expect("can't make the themes folder");
    std::fs::write(themes.join("mine.json"), your_themes().to_string())
        .expect("can't write the themes");
    if look.has_your_themes {
        let home = home.path().to_path_buf();
        cx.update(|cx| theme::syntax::read_yours_from(home, cx));
    }
    if look.has_files {
        fill(home.path());
        let home = home.path().to_path_buf();
        cx.update(|cx| tako_home::is_in(home, cx));
    }
    if let Some(crash) = &look.crash {
        tako_crash::save(home.path(), crash).expect("can't save the report");
        let home = home.path().to_path_buf();
        cx.update(|cx| crash_question::ask_about_crashes_in(home, NeverAsked, cx));
    }
    let mut settings = appearance_setting(mode);
    settings.extend(look.settings.as_object().cloned().unwrap_or_default());
    takod.set_settings_file(settings);
    (look.prepare)(&takod, home.path());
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
    let window = open_workspace_of(look.width, look.height, connector, &mut cx);
    let change = look.change;
    change_workspace(window, &mut cx, move |workspace, window, cx| {
        workspace.open_settings(None, window, cx);
        workspace
            .settings_page()
            .update(cx, |page, cx| change(page, window, cx));
    });
    cx.background_executor()
        .advance_clock(std::time::Duration::from_millis(200));
    cx.run_until_parked();
    for keys in look.keys.split_whitespace() {
        let keys = Keystroke::parse(keys).expect("the keystroke doesn't parse");
        cx.update_window(window.into(), |_, window, cx| {
            window.dispatch_keystroke(keys, cx)
        })
        .expect("can't press the key");
        cx.run_until_parked();
    }
    if let Some((x, y)) = look.mouse {
        let moved = MouseMoveEvent {
            position: gpui::point(px(x), px(y)),
            ..MouseMoveEvent::default()
        };
        cx.update_window(window.into(), |_, window, cx| {
            window.dispatch_event(moved.to_platform_input(), cx)
        })
        .expect("can't move the mouse");
        cx.run_until_parked();
    }
    picture_of(&mut cx, window.into())
}

fn preview(look: Look) {
    let light = render_look(ThemeMode::Light, &look);
    let dark = render_look(ThemeMode::Dark, &look);
    write_pictures(look.name, look.mockup, &light, &dark, &output_folder());
}

fn tokens_of_a_week(takod: &FakeTakod, _: &Path) {
    let used = json!({
        "agents": [
            {"name": "claude-code", "tokens": 2_400_000},
            {"name": "codex", "tokens": 860_000},
            {"name": "gemini", "tokens": null},
        ],
        "bots": [
            {"name": "Dependency bot", "tokens": 310_000},
            {"name": "Triage bot", "tokens": 42_000},
        ],
    });
    takod.set_reply(method::USAGE_LOG_SUM, used);
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn token_use_in_settings() {
    let used = Look {
        mockup: TOKEN_USE,
        prepare: tokens_of_a_week,
        change: |page, window, cx| page.pick_section(Section::AgentsAndModels, window, cx),
        ..Look::of("235-settings")
    };
    preview(Look {
        name: "235-settings-empty",
        prepare: |_, _| {},
        ..used.clone()
    });
    preview(Look {
        name: "235-settings-narrow",
        width: NARROW,
        ..used.clone()
    });
    preview(used);
}

fn no_space(takod: &FakeTakod, _: &Path) {
    takod.fail_next_setting_with(RpcError::internal("No space left on device"));
}

fn broken_file(takod: &FakeTakod, _: &Path) {
    takod.break_settings_file(Some(FileError {
        path: PathBuf::from("/Users/example/.tako/settings.yaml"),
        line: Some(4),
        column: None,
        message: "a tab can't start a line".to_string(),
    }));
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn practice_in_the_menu_bar() {
    let on = Look {
        mockup: MENU_BAR_PRACTICE,
        ..Look::of("279-on")
    };
    preview(Look {
        name: "279-off",
        settings: json!({"menu_bar_practice": "off"}),
        ..on.clone()
    });
    preview(on);
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn settings_screens() {
    preview(Look {
        mockup: GENERAL,
        settings: json!({
            "syntax_theme": {"dark": "Catppuccin Mocha"},
            "semantic_colors": "on",
        }),
        ..Look::with_pictures("222-general")
    });
    preview(Look {
        change: |page, window, cx| page.pick_section(Section::LoopsAndLearning, window, cx),
        ..Look::with_pictures("223-loops-and-learning")
    });
    preview(Look {
        mockup: NO_AI_DRILLS,
        settings: json!({"no_ai_drills": "on"}),
        change: |page, window, cx| page.pick_section(Section::LoopsAndLearning, window, cx),
        ..Look::of("262-no-ai-drills")
    });
    preview(Look {
        width: NARROW,
        has_your_themes: true,
        settings: json!({"syntax_theme": {"dark": "Midnight"}}),
        keys: "tab tab left",
        change: |page, window, cx| page.focus_the_search(window, cx),
        ..Look::with_pictures("223-narrow")
    });
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn settings_privacy_screens() {
    let privacy = |name| Look {
        mockup: PRIVACY,
        height: SCREEN_HEIGHT,
        change: |page, window, cx| page.pick_section(Section::PrivacyAndData, window, cx),
        ..Look::of(name)
    };
    preview(Look {
        has_files: true,
        ..privacy("224-privacy")
    });
    preview(Look {
        prepare: filevault_off_and_a_rebuild,
        ..privacy("224-filevault-off")
    });
    preview(Look {
        width: NARROW,
        height: WHOLE_PAGE,
        has_files: true,
        settings: json!({"crash_reports": "always"}),
        ..privacy("224-narrow")
    });
    preview(Look {
        mockup: PRIVACY_STATES,
        crash: Some(sample_crash()),
        ..Look::of("221-after-a-crash")
    });
}

fn knows_you(takod: &FakeTakod, _: &Path) {
    takod.set_reply(method::LEARNER_STATE, json!({"knows_you": true}));
}

fn cant_reset(takod: &FakeTakod, home: &Path) {
    knows_you(takod, home);
    let why = "A file in ~/.tako/learner can't be deleted.";
    takod.fail_with(method::LEARNER_RESET, RpcError::internal(why));
}

fn press_reset(page: &mut SettingsPage, window: &mut Window, cx: &mut Context<SettingsPage>) {
    page.pick_section(Section::PrivacyAndData, window, cx);
    page.reset_question()
        .update(cx, |question, cx| question.reset(cx));
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn settings_reset_screens() {
    let reset = |name| Look {
        mockup: RESET,
        height: WHOLE_PAGE,
        change: |page, window, cx| page.pick_section(Section::PrivacyAndData, window, cx),
        ..Look::of(name)
    };
    preview(Look {
        prepare: knows_you,
        ..reset("241-row")
    });
    preview(reset("241-nothing-yet"));
    preview(Look {
        prepare: knows_you,
        height: SCREEN_HEIGHT,
        change: |page, window, cx| {
            page.pick_section(Section::PrivacyAndData, window, cx);
            page.reset_question()
                .update(cx, |question, cx| question.ask(window, cx));
        },
        ..reset("241-question")
    });
    preview(Look {
        prepare: knows_you,
        change: press_reset,
        ..reset("241-done")
    });
    preview(Look {
        prepare: cant_reset,
        change: press_reset,
        ..reset("241-failed")
    });
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn settings_library_screens() {
    let library = |name| Look {
        mockup: LIBRARY,
        change: |page, window, cx| page.pick_section(Section::KnowledgeLibrary, window, cx),
        ..Look::of(name)
    };
    let search = |name| Look {
        change: |page, window, cx| {
            page.pick_section(Section::KnowledgeLibrary, window, cx);
            page.search_the_library_for("rate limit", window, cx);
        },
        ..library(name)
    };
    preview(library("220-nothing-linked"));
    preview(Look {
        prepare: three_folders,
        mouse: Some((800., 203.)),
        ..library("220-folders")
    });
    preview(Look {
        prepare: stopped_folders,
        ..library("220-stopped")
    });
    preview(Look {
        prepare: three_folders,
        mouse: Some((800., 222.)),
        ..search("220-search")
    });
    preview(Look {
        change: |page, window, cx| {
            page.pick_section(Section::KnowledgeLibrary, window, cx);
            page.show_a_folder_too_big_to_link(cx);
        },
        prepare: three_folders,
        ..library("220-too-big")
    });
    preview(Look {
        prepare: no_hits,
        ..search("220-search-finds-nothing")
    });
    preview(Look {
        prepare: no_index,
        ..search("220-search-failed")
    });
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn settings_by_meaning_screens() {
    let library = |name, prepare| Look {
        mockup: BY_MEANING,
        prepare,
        change: |page, window, cx| page.pick_section(Section::KnowledgeLibrary, window, cx),
        ..Look::of(name)
    };
    preview(library("225-one-folder", one_folder_has_it_on));
    preview(library("225-getting-the-model", getting_the_model));
    preview(library("225-reading", reading_a_folder));
    preview(library("225-no-model", no_model));
    preview(library("225-low-power", low_power_and_a_stopped_folder));
    preview(Look {
        width: NARROW,
        ..library("225-narrow", one_folder_has_it_on)
    });
    preview(Look {
        mouse: Some((800., 300.)),
        change: |page, window, cx| {
            page.pick_section(Section::KnowledgeLibrary, window, cx);
            page.search_the_library_for("slow down when the server is busy", window, cx);
        },
        ..library("225-search", found_by_words_and_meaning)
    });
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn settings_menu_screens() {
    preview(Look {
        change: |page, window, cx| page.open_font_menu(FontPicker::Ui, window, cx),
        ..Look::with_pictures("223-font-menu")
    });
    preview(Look {
        change: |page, window, cx| page.open_font_menu(FontPicker::Code, window, cx),
        keys: "d i n g",
        ..Look::with_pictures("223-font-search")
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
        change: |page, window, cx| page.search_for("inlay", window, cx),
        ..Look::with_pictures("223-search")
    });
    preview(Look {
        change: |page, window, cx| page.search_for("theme", window, cx),
        ..Look::with_pictures("223-search-themes")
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
        change: |page, _, cx| page.install_the_tako_command(cx),
        ..Look::with_pictures("223-install-failed")
    });
    preview(Look {
        prepare: no_space,
        change: |page, _, cx| page.change(Picker::Completion.key(), json!("off"), cx),
        ..Look::with_pictures("223-not-saved")
    });
    preview(Look {
        width: NARROW,
        settings: json!({
            "completion": "sometimes",
            "ui_font": "Comic Mono",
            "syntax_theme": {"light": "Neon", "dark": "Neon"},
        }),
        ..Look::with_pictures("223-cant-read")
    });
    preview(Look {
        prepare: broken_file,
        ..Look::with_pictures("223-broken-file")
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
