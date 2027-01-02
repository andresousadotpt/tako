use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use gpui::{Modifiers, TestAppContext, VisualTestContext, WindowHandle};
use gpui_component::ActiveTheme;
use serde_json::json;
use tako_app::transcript::Entry;
use tako_protocol::agent::PermissionMode;
use tako_protocol::arm::ArmId;
use tako_protocol::repo_or_folder::RepoOrFolder;
use tako_protocol::types::{
    MismatchData, RunningTerminal, SessionId, SessionState, SessionSummary, SessionTitle, Status,
    TerminalId,
};
use tako_protocol::{Outcome, PROTOCOL, RpcError, code, method};
use tako_testkit::FakeTakod;

use crate::actions::{InstallCli, UseDarkAppearance, UseLightAppearance};
use crate::arm_card;
use crate::connector::Connector;
use crate::fake_connector::FakeConnector;
use crate::labels;
use crate::link_state::LinkState;
use crate::pages::Page;
use crate::session_view::Target;
use crate::shell;
use crate::theme::fonts::{DEFAULT_MONO_FONT, DEFAULT_UI_FONT};
use crate::theme::palette::{DARK, LIGHT, Palette};
use crate::theme::{self, TakoTheme};
use crate::workspace::{Selection, Workspace};

mod activity;
mod agent_catalog;
mod appearance;
mod arms_page;
mod ask_an_agent;
mod attach;
mod blank;
mod bots_changes;
mod bots_chat;
mod bots_edit;
mod bots_memory;
mod bots_new;
mod bots_page;
mod bots_runs;
mod bots_settings;
mod brain_map;
mod buttons;
mod compare;
mod copy_text;
mod crash_question;
mod debt_reminder;
mod delete_session;
mod editor;
mod explain;
mod failed_arm;
mod flash_round;
mod getting_an_agent;
mod guess;
mod keep_rule;
mod learning_session;
mod library;
mod long_log;
mod loop_canvas;
mod mac_keys;
mod menu_bar;
mod menus;
mod messages;
mod new_session;
mod no_folder;
mod notes_page;
mod notifications;
mod open_in_terminal;
mod palette;
mod permission_box;
mod plain_folder;
mod plan;
mod practice_page;
mod privacy;
mod progress_page;
mod pull_request_story;
mod pull_requests;
#[cfg(debug_assertions)]
mod real_window;
mod rename_session;
mod repos_page;
mod reset;
mod restart;
mod retro;
mod save_this;
mod schedules_page;
mod scribe;
mod settings_page;
mod shortcut;
mod side_pane;
mod start_again;
mod stop_and_folders;
mod terminal;
mod top_bar;
mod trust;
mod unsent_text;
mod usage;
mod voiceover;

struct Harness {
    takod: Arc<FakeTakod>,
    connector: Arc<FakeConnector>,
    quits: Rc<Cell<u32>>,
}

impl Harness {
    fn start(cx: &mut TestAppContext) -> Harness {
        Harness::start_with(cx, FakeTakod::new(), true)
    }

    fn start_with(cx: &mut TestAppContext, takod: Arc<FakeTakod>, reachable: bool) -> Harness {
        let connector = Arc::new(FakeConnector::new(Arc::clone(&takod), reachable));
        let quits = Rc::new(Cell::new(0));
        let quit_count = Rc::clone(&quits);
        let shell_connector: Arc<dyn Connector> = connector.clone();
        cx.update(|cx| {
            shell::start(
                shell_connector,
                Rc::new(move |_| quit_count.set(quit_count.get() + 1)),
                cx,
            )
        });
        cx.run_until_parked();
        Harness {
            takod,
            connector,
            quits,
        }
    }

    fn window(&self, cx: &mut TestAppContext) -> WindowHandle<Workspace> {
        cx.update(|cx| shell::window(cx))
            .expect("no tako window is open")
    }

    fn selection(&self, cx: &mut TestAppContext) -> Selection {
        self.window(cx)
            .read_with(cx, |workspace, _| workspace.selection().clone())
            .unwrap()
    }

    fn state(&self, cx: &mut TestAppContext) -> LinkState {
        cx.update(|cx| shell::connection(cx).read(cx).state())
    }

    fn calls_to(&self, method: &str) -> usize {
        self.takod
            .calls()
            .iter()
            .filter(|call| **call == method)
            .count()
    }

    fn set_reachable(&self, reachable: bool) {
        self.connector.reachable.store(reachable, Ordering::SeqCst);
    }

    fn click(&self, selector: &'static str, cx: &mut TestAppContext) {
        let mut window = VisualTestContext::from_window(self.window(cx).into(), cx);
        let bounds = window
            .debug_bounds(selector)
            .unwrap_or_else(|| panic!("nothing on screen is named {selector}"));
        window.simulate_click(bounds.center(), Modifiers::none());
        cx.run_until_parked();
    }

    fn hover(&self, selector: &'static str, cx: &mut TestAppContext) {
        let mut window = VisualTestContext::from_window(self.window(cx).into(), cx);
        let bounds = window
            .debug_bounds(selector)
            .unwrap_or_else(|| panic!("nothing on screen is named {selector}"));
        window.simulate_mouse_move(bounds.center(), None, Modifiers::none());
        cx.executor().advance_clock(arm_card::CARD_DELAY);
        cx.run_until_parked();
    }

    fn is_on_screen(&self, selector: &'static str, cx: &mut TestAppContext) -> bool {
        let mut window = VisualTestContext::from_window(self.window(cx).into(), cx);
        window.debug_bounds(selector).is_some()
    }

    fn fits_the_window(&self, selector: &'static str, cx: &mut TestAppContext) -> bool {
        let mut window = VisualTestContext::from_window(self.window(cx).into(), cx);
        let width = window.update(|window, _| window.viewport_size().width);
        let shown = window.debug_bounds(selector);
        shown.is_some_and(|bounds| bounds.right() <= width)
    }
}

fn session(id: &str, folder: &str) -> SessionSummary {
    SessionSummary {
        session: SessionId(id.to_string()),
        title: SessionTitle::default(),
        folders: vec![PathBuf::from(folder)],
        scratch: None,
        state: SessionState::Done,
        waits_for: None,
        pull_requests_ended: None,
    }
}

fn mismatch(arms: u32) -> RpcError {
    let data = MismatchData {
        takod_protocol: PROTOCOL + 1,
        takod_version: "9.9.9".to_string(),
        arms,
        bots: 0,
        shells: 0,
    };
    RpcError::protocol_mismatch(PROTOCOL, data)
}

fn shell_status() -> Status {
    Status {
        shells: 1,
        terminals: vec![RunningTerminal {
            terminal: TerminalId("t1".to_string()),
            session: SessionId("1".to_string()),
            folder: Some(PathBuf::from("/Users/example/repos/api")),
            repo: None,
            cli: None,
            title: "npm run dev".to_string(),
            session_title: None,
        }],
        ..Status::default()
    }
}

#[gpui::test]
fn the_window_opens_with_the_sidebar_and_the_new_session_page(cx: &mut TestAppContext) {
    let harness = Harness::start(cx);
    assert_eq!(harness.selection(cx), Selection::Home);
    assert_eq!(harness.state(cx), LinkState::Connected);
    assert!(harness.is_on_screen("sidebar", cx));
    assert!(harness.is_on_screen("main-area", cx));
    assert!(harness.is_on_screen("new-session-page", cx));
    assert!(!harness.is_on_screen("banner", cx));
}

#[gpui::test]
fn the_app_says_hello_then_lists_sessions(cx: &mut TestAppContext) {
    let harness = Harness::start(cx);
    let calls = harness.takod.calls();
    assert_eq!(calls.first(), Some(&method::HELLO));
    assert!(calls.contains(&method::SESSION_LIST));
    assert!(harness.takod.is_listened_to());
}

#[gpui::test]
fn sessions_from_takod_show_in_the_sidebar(cx: &mut TestAppContext) {
    let takod = FakeTakod::new();
    takod.set_sessions(vec![session("1", "/Users/example/repos/api")]);
    let harness = Harness::start_with(cx, takod, true);
    harness.click("session-1", cx);
    assert_eq!(
        harness.selection(cx),
        Selection::Session(SessionId("1".to_string()))
    );
}

#[gpui::test]
fn the_search_shows_only_sessions_whose_title_matches(cx: &mut TestAppContext) {
    let takod = FakeTakod::new();
    takod.set_sessions(vec![
        session("api", "/Users/example/repos/api"),
        session("web", "/Users/example/repos/web"),
    ]);
    let harness = Harness::start_with(cx, takod, true);
    harness.click("session-search", cx);
    let window = harness.window(cx);
    cx.simulate_input(window.into(), "WE");
    cx.run_until_parked();
    assert!(harness.is_on_screen("session-web", cx));
    assert!(!harness.is_on_screen("session-api", cx));
    cx.simulate_input(window.into(), "x");
    cx.run_until_parked();
    assert!(!harness.is_on_screen("session-web", cx));
}

#[gpui::test]
fn new_session_goes_home(cx: &mut TestAppContext) {
    let takod = FakeTakod::new();
    takod.set_sessions(vec![session("1", "/Users/example/repos/api")]);
    let harness = Harness::start_with(cx, takod, true);
    harness.click("session-1", cx);
    harness.click("new-session", cx);
    assert_eq!(harness.selection(cx), Selection::Home);
    harness.click("session-1", cx);
    let window = harness.window(cx);
    cx.simulate_keystrokes(window.into(), "cmd-n");
    cx.run_until_parked();
    assert_eq!(harness.selection(cx), Selection::Home);
}

#[gpui::test]
fn a_page_in_the_sidebar_shows_its_empty_state(cx: &mut TestAppContext) {
    let harness = Harness::start(cx);
    harness.click("page-bots", cx);
    assert_eq!(harness.selection(cx), Selection::Page(Page::Bots));
    assert!(harness.is_on_screen("no-bots-yet", cx));
}

#[gpui::test]
fn cmd_w_closes_the_window_and_sends_nothing(cx: &mut TestAppContext) {
    let harness = Harness::start(cx);
    let calls_before = harness.takod.calls();
    let window = harness.window(cx);
    cx.simulate_keystrokes(window.into(), "cmd-w");
    cx.run_until_parked();
    assert!(cx.update(|cx| shell::window(cx)).is_none());
    assert_eq!(harness.takod.calls(), calls_before);
    assert_eq!(harness.quits.get(), 0);
}

#[gpui::test]
fn cmd_q_quits_without_asking_and_leaves_takod_running(cx: &mut TestAppContext) {
    let harness = Harness::start(cx);
    let calls_before = harness.takod.calls();
    let window = harness.window(cx);
    cx.simulate_keystrokes(window.into(), "cmd-q");
    cx.run_until_parked();
    assert_eq!(harness.quits.get(), 1);
    assert!(!cx.has_pending_prompt());
    assert_eq!(harness.takod.calls(), calls_before);
}

#[gpui::test]
fn stop_all_and_quit_stops_takod_then_quits(cx: &mut TestAppContext) {
    let harness = Harness::start(cx);
    cx.update(shell::stop_all_and_quit);
    cx.run_until_parked();
    assert_eq!(harness.calls_to(method::STOP_ALL), 1);
    assert_eq!(harness.quits.get(), 1);
}

#[gpui::test]
fn show_session_selects_the_session_and_replies(cx: &mut TestAppContext) {
    let takod = FakeTakod::new();
    takod.set_sessions(vec![session("1", "/Users/example/repos/api")]);
    let harness = Harness::start_with(cx, takod, true);
    harness.takod.ask_app(
        5,
        method::APP_SHOW,
        Some(json!({"about": {"session": "1"}})),
    );
    cx.run_until_parked();
    assert_eq!(
        harness.selection(cx),
        Selection::Session(SessionId("1".to_string()))
    );
    assert_eq!(
        harness.takod.responses(),
        vec![(5, Outcome::Success(json!({})))]
    );
}

#[gpui::test]
fn show_session_opens_the_window_again_after_cmd_w(cx: &mut TestAppContext) {
    let takod = FakeTakod::new();
    takod.set_sessions(vec![session("1", "/Users/example/repos/api")]);
    let harness = Harness::start_with(cx, takod, true);
    let window = harness.window(cx);
    cx.simulate_keystrokes(window.into(), "cmd-w");
    cx.run_until_parked();
    harness.takod.ask_app(
        5,
        method::APP_SHOW,
        Some(json!({"about": {"session": "1"}})),
    );
    cx.run_until_parked();
    assert_eq!(
        harness.selection(cx),
        Selection::Session(SessionId("1".to_string()))
    );
    assert_eq!(harness.takod.responses().len(), 1);
}

#[gpui::test]
fn the_app_refuses_requests_it_doesnt_know(cx: &mut TestAppContext) {
    let harness = Harness::start(cx);
    harness.takod.ask_app(6, "app.dance", None);
    harness.takod.ask_app(7, method::APP_SHOW, None);
    harness.takod.ask_app(
        8,
        method::APP_SHOW,
        Some(json!({"about": {"session": "404"}})),
    );
    cx.run_until_parked();
    let codes: Vec<_> = harness
        .takod
        .responses()
        .into_iter()
        .map(|(id, outcome)| match outcome {
            Outcome::Failure(error) => (id, error.code),
            Outcome::Success(_) => panic!("request {id} succeeded"),
        })
        .collect();
    assert!(codes.contains(&(6, code::METHOD_NOT_FOUND)));
    assert!(codes.contains(&(7, code::INVALID_PARAMS)));
    assert!(codes.contains(&(8, code::NOT_FOUND)));
}

#[gpui::test]
fn a_status_change_updates_the_arm_count(cx: &mut TestAppContext) {
    let harness = Harness::start(cx);
    let status = Status {
        arms: 3,
        ..Status::default()
    };
    harness.takod.notify_app(
        method::STATUS_CHANGED,
        Some(serde_json::to_value(status).unwrap()),
    );
    cx.run_until_parked();
    let arms = cx.update(|cx| shell::connection(cx).read(cx).status().arms);
    assert_eq!(arms, 3);
}

#[gpui::test]
fn a_lost_connection_shows_reconnecting_after_a_second(cx: &mut TestAppContext) {
    let harness = Harness::start(cx);
    harness.set_reachable(false);
    harness.takod.close();
    cx.run_until_parked();
    assert_eq!(harness.state(cx), LinkState::Connecting);
    cx.executor().advance_clock(Duration::from_millis(1600));
    cx.run_until_parked();
    assert_eq!(harness.state(cx), LinkState::Reconnecting);
    assert!(harness.is_on_screen("banner", cx));

    harness.set_reachable(true);
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    assert_eq!(harness.state(cx), LinkState::Connected);
    assert_eq!(harness.calls_to(method::HELLO), 2);
}

#[gpui::test]
fn takod_that_doesnt_start_in_3_seconds_offers_try_again(cx: &mut TestAppContext) {
    let harness = Harness::start_with(cx, FakeTakod::new(), false);
    assert_eq!(harness.connector.starts.load(Ordering::SeqCst), 1);
    cx.executor().advance_clock(Duration::from_secs(3));
    cx.run_until_parked();
    assert_eq!(harness.state(cx), LinkState::NotStarted);

    harness.set_reachable(true);
    harness.click("banner-action", cx);
    assert_eq!(harness.state(cx), LinkState::Connected);
}

#[gpui::test]
fn after_stop_all_from_elsewhere_the_app_doesnt_restart_takod(cx: &mut TestAppContext) {
    let harness = Harness::start(cx);
    harness
        .takod
        .notify_app(method::STOPPING, Some(json!({"reason": "stop_all"})));
    harness.takod.close();
    cx.run_until_parked();
    assert_eq!(harness.state(cx), LinkState::Stopped);
    assert_eq!(harness.connector.starts.load(Ordering::SeqCst), 0);
}

#[gpui::test]
fn a_mismatch_with_no_shells_restarts_takod_without_asking(cx: &mut TestAppContext) {
    let takod = FakeTakod::new();
    takod.fail_hello_with(mismatch(3));
    let harness = Harness::start_with(cx, takod, true);
    assert!(!cx.has_pending_prompt());
    assert_eq!(harness.calls_to(method::QUIT_WHEN_IDLE), 1);
    assert_eq!(
        harness.state(cx),
        LinkState::Restarting { arms: 3, bots: 0 }
    );
}

fn appearance_file(value: &str) -> serde_json::Map<String, serde_json::Value> {
    let mut settings = serde_json::Map::new();
    settings.insert("appearance".to_string(), json!(value));
    settings
}

fn assert_draws_with(palette: &'static Palette, cx: &mut TestAppContext) {
    cx.update(|cx| {
        assert_eq!(cx.palette(), palette);
        assert_eq!(cx.theme().background, theme::hsla(palette.background));
        assert_eq!(cx.theme().foreground, theme::hsla(palette.text));
    });
}

#[gpui::test]
fn light_and_dark_draw_with_tako_s_palette(cx: &mut TestAppContext) {
    let harness = Harness::start(cx);
    let window = harness.window(cx);
    cx.dispatch_action(window.into(), UseDarkAppearance);
    cx.run_until_parked();
    assert_draws_with(&DARK, cx);
    cx.dispatch_action(window.into(), UseLightAppearance);
    cx.run_until_parked();
    assert_draws_with(&LIGHT, cx);
}

#[gpui::test]
fn the_bundled_fonts_are_the_default(cx: &mut TestAppContext) {
    let _harness = Harness::start(cx);
    cx.update(|cx| {
        assert_eq!(cx.theme().font_family, DEFAULT_UI_FONT);
        assert_eq!(cx.theme().mono_font_family, DEFAULT_MONO_FONT);
    });
}

#[gpui::test]
fn a_font_that_is_not_installed_falls_back_to_the_bundled_one(cx: &mut TestAppContext) {
    let takod = FakeTakod::new();
    let mut settings = appearance_file("dark");
    settings.insert("ui_font".to_string(), json!("Gone Sans"));
    settings.insert("mono_font".to_string(), json!("Gone Mono"));
    takod.set_settings_file(settings);
    let _harness = Harness::start_with(cx, takod, true);
    cx.update(|cx| {
        assert!(cx.theme().is_dark());
        assert_eq!(cx.theme().font_family, DEFAULT_UI_FONT);
        assert_eq!(cx.theme().mono_font_family, DEFAULT_MONO_FONT);
    });
}

#[gpui::test]
fn the_app_uses_the_appearance_from_settings(cx: &mut TestAppContext) {
    let takod = FakeTakod::new();
    takod.set_settings_file(appearance_file("dark"));
    let harness = Harness::start_with(cx, takod, true);
    assert!(cx.update(|cx| cx.theme().is_dark()));

    harness.takod.set_settings_file(appearance_file("light"));
    harness.takod.notify_app(
        method::SETTINGS_CHANGED,
        Some(json!({"keys": [["appearance"]]})),
    );
    cx.run_until_parked();
    assert!(!cx.update(|cx| cx.theme().is_dark()));
}

fn syntax_theme_file(light: &str) -> serde_json::Map<String, serde_json::Value> {
    let mut settings = appearance_file("light");
    settings.insert("syntax_theme".to_string(), json!({"light": light}));
    settings
}

fn shown_keyword(cx: &mut TestAppContext) -> Option<gpui::Hsla> {
    cx.update(|cx| {
        let colors = &cx.theme().highlight_theme.style.syntax;
        colors.style("keyword").and_then(|style| style.color)
    })
}

#[gpui::test]
fn a_new_syntax_theme_shows_at_once(cx: &mut TestAppContext) {
    let home = tempfile::tempdir().unwrap();
    cx.update(|cx| theme::syntax::read_yours_from(home.path().to_path_buf(), cx));
    let takod = FakeTakod::new();
    takod.set_settings_file(syntax_theme_file("Mine"));
    let harness = Harness::start_with(cx, takod, true);
    let tako = shown_keyword(cx);
    let syntax_themes_changed = |cx: &mut TestAppContext| {
        harness.takod.notify_app(
            method::SETTINGS_CHANGED,
            Some(json!({"keys": [["syntax_theme"]]})),
        );
        cx.run_until_parked();
    };

    let folder = tako_protocol::syntax_themes::folder(home.path());
    std::fs::create_dir(&folder).unwrap();
    let mine = json!({"themes": [{
        "name": "Mine",
        "appearance": "light",
        "style": {"syntax": {"keyword": {"color": "#112233"}}},
    }]});
    std::fs::write(folder.join("mine.json"), mine.to_string()).unwrap();
    syntax_themes_changed(cx);
    assert_eq!(shown_keyword(cx), Some(gpui::rgb(0x112233).into()));

    harness.takod.set_settings_file(syntax_theme_file("tako"));
    syntax_themes_changed(cx);
    assert_eq!(shown_keyword(cx), tako);
}

#[gpui::test]
fn the_view_menu_saves_light_or_dark_to_settings(cx: &mut TestAppContext) {
    let harness = Harness::start(cx);
    let window = harness.window(cx);
    cx.dispatch_action(window.into(), UseDarkAppearance);
    cx.run_until_parked();
    assert!(cx.update(|cx| cx.theme().is_dark()));
    cx.dispatch_action(window.into(), UseLightAppearance);
    cx.run_until_parked();
    assert!(!cx.update(|cx| cx.theme().is_dark()));

    let writes: Vec<_> = harness
        .takod
        .settings_writes()
        .into_iter()
        .map(|write| (write.key, write.value, write.shown))
        .collect();
    let key = vec!["appearance".to_string()];
    assert_eq!(
        writes,
        vec![
            (key.clone(), json!("dark"), serde_json::Value::Null),
            (key, json!("light"), json!("dark")),
        ]
    );
}

#[gpui::test]
fn install_cli_outside_tako_app_says_so(cx: &mut TestAppContext) {
    let harness = Harness::start(cx);
    let window = harness.window(cx);
    cx.dispatch_action(window.into(), InstallCli);
    cx.run_until_parked();
    let (message, detail) = cx.pending_prompt().expect("the app didn't tell you");
    assert_eq!(message, "tako can't install the CLI");
    assert!(detail.contains("tako.app"), "{detail}");
}

const API_FOLDER: &str = "/Users/example/repos/api";
const WEB_FOLDER: &str = "/Users/example/repos/web";

#[gpui::test]
fn arm_notifications_reach_the_live_sessions(cx: &mut TestAppContext) {
    let harness = Harness::start(cx);
    let worktree = "/Users/example/.tako/worktrees/api/claude-code-1";
    harness.takod.notify_app(
        method::SESSION_CHANGED,
        Some(json!({
            "session": "api",
            "folders": ["/Users/example/repos/api"],
            "repos": [],
            "mode": "ask",
            "model": null,
            "arms": [{
                "arm": "claude-code-1",
                "agent": "claude-code",
                "repo": "github.com/acme/api",
                "worktree": worktree,
                "branch": "tako/api/claude-code-1",
                "state": "running",
                "mode": null,
                "model": null,
                "paused": null,
                "in_turn": false,
            }],
        })),
    );
    harness.takod.notify_app(
        method::ARM_STARTED,
        Some(json!({
            "arm": "claude-code-1",
            "session": "api",
            "agent": "claude-code",
            "folder": worktree,
        })),
    );
    harness.takod.notify_app(
        method::ARM_UPDATE,
        Some(json!({
            "arm": "claude-code-1",
            "update": {
                "sessionUpdate": "user_message_chunk",
                "content": {"type": "text", "text": "Add retry."},
            },
        })),
    );
    cx.run_until_parked();
    let entries = cx.update(|cx| {
        let connection = shell::connection(cx).read(cx);
        let session = connection
            .live_sessions()
            .session(&SessionId("api".to_string()))
            .expect("the session isn't live");
        let arm = session
            .arm(&ArmId("claude-code-1".to_string()))
            .expect("the arm isn't live");
        arm.transcript().entries().to_vec()
    });
    assert_eq!(entries, [Entry::You("Add retry.".to_string())]);
}

const API_WORKTREE: &str = "/Users/example/.tako/worktrees/api";

fn listed_arm(arm: &str, agent: &str, in_turn: bool) -> serde_json::Value {
    json!({
        "arm": arm,
        "agent": agent,
        "repo": "github.com/acme/api",
        "worktree": format!("{API_WORKTREE}/{arm}"),
        "branch": format!("tako/api/{arm}"),
        "state": "running",
        "mode": null,
        "model": null,
        "paused": null,
        "in_turn": in_turn,
    })
}

fn api_session(arms: Vec<serde_json::Value>) -> serde_json::Value {
    json!({
        "session": "api",
        "folders": [API_FOLDER],
        "repos": [],
        "mode": "ask",
        "model": null,
        "arms": arms,
    })
}

fn shown_name(name: &str) -> &str {
    match name {
        "claude-code" => "Claude Code",
        "codex" => "Codex",
        other => other,
    }
}

fn ready_agent(name: &str) -> serde_json::Value {
    json!({
        "name": name,
        "shown_name": shown_name(name),
        "source": "shipped",
        "state": "ready",
        "reason": null,
        "version": "1.0.0",
        "modes": ["ask"],
        "models": [],
        "grayed_out_models": [],
        "efforts": [],
        "attach": {
            "command": "claude",
            "on_path": true,
            "note": "Claude Code may ask once per repo whether you trust it. Pick Yes.",
        },
    })
}

fn open_api_session(arms: Vec<serde_json::Value>, cx: &mut TestAppContext) -> Harness {
    open_api_session_with(arms, vec![ready_agent("claude-code")], cx)
}

fn open_api_session_with(
    arms: Vec<serde_json::Value>,
    agents: Vec<serde_json::Value>,
    cx: &mut TestAppContext,
) -> Harness {
    let takod = FakeTakod::new();
    takod.set_sessions(vec![session("api", API_FOLDER)]);
    takod.set_reply(method::SESSION_GET, api_session(arms));
    takod.set_reply(method::AGENT_LIST, json!({"agents": agents}));
    takod.set_reply(
        method::ARM_HISTORY,
        json!({"updates": [
            {
                "sessionUpdate": "user_message_chunk",
                "content": {"type": "text", "text": "Add retry with backoff."},
            },
            {
                "sessionUpdate": "tool_call",
                "toolCallId": "call-1",
                "title": "Read lib/net.ts",
                "kind": "read",
                "status": "completed",
                "locations": [{"path": format!("{API_WORKTREE}/codex-1/lib/net.ts")}],
            },
            {
                "sessionUpdate": "agent_message_chunk",
                "content": {"type": "text", "text": "I found `withRetry()`."},
            },
        ]}),
    );
    let harness = Harness::start_with(cx, takod, true);
    harness.click("session-api", cx);
    harness
}

fn x_of(harness: &Harness, selector: &'static str, cx: &mut TestAppContext) -> gpui::Pixels {
    let mut window = VisualTestContext::from_window(harness.window(cx).into(), cx);
    window
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("nothing on screen is named {selector}"))
        .origin
        .x
}

fn type_in_composer(harness: &Harness, text: &str, cx: &mut TestAppContext) {
    harness.click("composer-input", cx);
    let window = harness.window(cx);
    cx.simulate_input(window.into(), text);
    cx.run_until_parked();
}

#[gpui::test]
fn selecting_a_session_loads_it_and_the_first_arms_history(cx: &mut TestAppContext) {
    let harness = open_api_session(vec![listed_arm("codex-1", "codex", false)], cx);
    assert_eq!(harness.calls_to(method::SESSION_GET), 1);
    assert_eq!(
        harness.takod.sent(method::PERMISSION_LIST),
        [json!({}), json!({"session": "api"})]
    );
    assert_eq!(
        harness.takod.sent(method::ARM_HISTORY),
        [json!({"arm": "codex-1"})]
    );
    assert!(harness.is_on_screen("session-header", cx));
    assert!(harness.is_on_screen("arm-chip-codex-1", cx));
}

#[gpui::test]
fn chips_follow_the_start_order(cx: &mut TestAppContext) {
    let harness = open_api_session(
        vec![
            listed_arm("codex-1", "codex", false),
            listed_arm("claude-code-1", "claude-code", false),
        ],
        cx,
    );
    let codex = x_of(&harness, "arm-chip-codex-1", cx);
    let claude = x_of(&harness, "arm-chip-claude-code-1", cx);
    let new_arm = x_of(&harness, "new-arm-chip", cx);
    assert!(codex < claude && claude < new_arm);
}

#[gpui::test]
fn hovering_or_clicking_a_chip_opens_its_card(cx: &mut TestAppContext) {
    let harness = open_api_session(
        vec![
            listed_arm("codex-1", "codex", false),
            listed_arm("claude-code-1", "claude-code", false),
        ],
        cx,
    );
    assert!(!harness.is_on_screen("arm-card-claude-code-1", cx));
    harness.hover("arm-chip-claude-code-1", cx);
    assert!(harness.is_on_screen("arm-card-claude-code-1", cx));
    assert!(!harness.is_on_screen("arm-card-codex-1", cx));

    harness.click("arm-chip-claude-code-1", cx);
    let picked = harness
        .window(cx)
        .read_with(cx, |workspace, cx| {
            workspace.session_view().read(cx).picked().cloned()
        })
        .unwrap();
    assert_eq!(
        picked,
        Some(Target::Arm(ArmId("claude-code-1".to_string())))
    );
    assert!(harness.is_on_screen("arm-card-claude-code-1", cx));

    harness.hover("session-header", cx);
    assert!(!harness.is_on_screen("arm-card-claude-code-1", cx));

    harness.click("arm-chip-codex-1", cx);
    assert!(harness.is_on_screen("arm-card-codex-1", cx));
}

#[gpui::test]
fn the_transcript_shows_the_prompt_the_tool_call_and_the_text(cx: &mut TestAppContext) {
    let harness = open_api_session(vec![listed_arm("codex-1", "codex", false)], cx);
    let entries = cx.update(|cx| {
        let connection = shell::connection(cx).read(cx);
        let session = connection
            .live_sessions()
            .session(&SessionId("api".to_string()))
            .expect("the session isn't live");
        let arm = session
            .arm(&ArmId("codex-1".to_string()))
            .expect("the arm isn't live");
        arm.transcript().entries().len()
    });
    assert_eq!(entries, 3);
    assert!(harness.is_on_screen("entry-0", cx));
    assert!(harness.is_on_screen("entry-1", cx));
    assert!(harness.is_on_screen("entry-2", cx));

    harness.takod.notify_app(
        method::ARM_UPDATE,
        Some(json!({
            "arm": "codex-1",
            "update": {
                "sessionUpdate": "agent_thought_chunk",
                "content": {"type": "text", "text": "Next, the client."},
            },
        })),
    );
    cx.run_until_parked();
    assert!(harness.is_on_screen("entry-3", cx));
}

#[gpui::test]
fn the_composer_starts_a_new_arm_in_a_session_with_none(cx: &mut TestAppContext) {
    let harness = open_api_session(Vec::new(), cx);
    assert!(harness.is_on_screen("new-arm-state", cx));
    type_in_composer(&harness, "Add retry.", cx);
    let window = harness.window(cx);
    cx.simulate_keystrokes(window.into(), "enter");
    cx.run_until_parked();
    assert_eq!(
        harness.takod.sent(method::ARM_START),
        [json!({
            "session": "api",
            "repo": null,
            "agent": "claude-code",
            "prompt": "Add retry.",
            "worktree_of": null,
            "model": null,
            "arm_file": null,
        })]
    );
    assert_eq!(harness.calls_to(method::ARM_PROMPT), 0);
}

#[gpui::test]
fn a_session_with_no_arms_shows_the_composer_under_the_title_and_no_arms_row(
    cx: &mut TestAppContext,
) {
    let harness = open_api_session(Vec::new(), cx);
    assert!(harness.is_on_screen("hero-logo", cx));
    assert!(harness.is_on_screen("composer", cx));
    assert!(!harness.is_on_screen("arm-chips", cx));
}

#[gpui::test]
fn the_composer_prompts_the_selected_arm(cx: &mut TestAppContext) {
    let harness = open_api_session(
        vec![
            listed_arm("codex-1", "codex", false),
            listed_arm("claude-code-1", "claude-code", false),
        ],
        cx,
    );
    harness.click("arm-chip-claude-code-1", cx);
    type_in_composer(&harness, "Now the web app.", cx);
    harness.click("send-button", cx);
    assert_eq!(
        harness.takod.sent(method::ARM_PROMPT),
        [json!({"arm": "claude-code-1", "prompt": "Now the web app."})]
    );
    assert_eq!(harness.calls_to(method::ARM_START), 0);
}

#[gpui::test]
fn an_error_from_takod_shows_under_the_composer(cx: &mut TestAppContext) {
    let harness = open_api_session(vec![listed_arm("codex-1", "codex", false)], cx);
    harness.takod.fail_with(
        method::ARM_PROMPT,
        RpcError::new(code::ARM_BUSY, "codex-1 is working on a prompt."),
    );
    type_in_composer(&harness, "Again.", cx);
    harness.click("send-button", cx);
    assert!(harness.is_on_screen("composer-error", cx));
}

#[gpui::test]
fn cancel_on_the_card_and_esc_in_the_composer_cancel_the_turn(cx: &mut TestAppContext) {
    let harness = open_api_session(vec![listed_arm("codex-1", "codex", true)], cx);
    harness.hover("arm-chip-codex-1", cx);
    harness.click("cancel-codex-1", cx);
    harness.click("composer-input", cx);
    let window = harness.window(cx);
    cx.simulate_keystrokes(window.into(), "escape");
    cx.run_until_parked();
    assert_eq!(
        harness.takod.sent(method::ARM_CANCEL),
        [json!({"arm": "codex-1"}), json!({"arm": "codex-1"})]
    );
}

#[gpui::test]
fn the_view_loads_the_session_again_after_a_reconnect(cx: &mut TestAppContext) {
    let harness = open_api_session(vec![listed_arm("codex-1", "codex", false)], cx);
    harness.takod.close();
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_millis(100));
    cx.run_until_parked();
    assert_eq!(harness.state(cx), LinkState::Connected);
    assert_eq!(harness.calls_to(method::SESSION_GET), 2);
    assert_eq!(harness.calls_to(method::ARM_HISTORY), 2);
}

fn asked_to_run(permission: &str, arm: &str, options: serde_json::Value) -> serde_json::Value {
    json!({
        "permission": permission,
        "session": "api",
        "arm": arm,
        "tool_call": {
            "toolCallId": "call-1",
            "title": "`pnpm test sync`",
            "kind": "execute",
            "rawInput": {"command": "pnpm test sync"},
        },
        "options": options,
        "suggested": ["run(pnpm test *)"],
        "repo_folder": null,
    })
}

fn claude_options() -> serde_json::Value {
    json!([
        {"optionId": "allow_always", "name": "Always allow", "kind": "allow_always"},
        {"optionId": "allow", "name": "Allow", "kind": "allow_once"},
        {"optionId": "reject", "name": "Reject", "kind": "reject_once"},
    ])
}

fn ask(harness: &Harness, asked: serde_json::Value, cx: &mut TestAppContext) {
    harness
        .takod
        .notify_app(method::PERMISSION_ASKED, Some(asked));
    cx.run_until_parked();
}

fn close(harness: &Harness, permission: &str, cx: &mut TestAppContext) {
    harness.takod.notify_app(
        method::PERMISSION_CLOSED,
        Some(json!({"permission": permission, "outcome": "selected"})),
    );
    cx.run_until_parked();
}

#[gpui::test]
fn a_prompt_shows_on_top_of_the_composer(cx: &mut TestAppContext) {
    let harness = open_api_session(vec![listed_arm("codex-1", "codex", true)], cx);
    ask(
        &harness,
        asked_to_run("p1", "codex-1", claude_options()),
        cx,
    );
    assert!(harness.is_on_screen("prompt-p1", cx));
    assert!(harness.is_on_screen("composer", cx));
    assert!(harness.is_on_screen("allow-once-p1", cx));
    assert!(harness.is_on_screen("deny-p1", cx));
    assert!(harness.is_on_screen("prompt-title-p1", cx));
}

#[gpui::test]
fn allow_once_sends_the_agents_allow_once_option(cx: &mut TestAppContext) {
    let harness = open_api_session(vec![listed_arm("codex-1", "codex", true)], cx);
    ask(
        &harness,
        asked_to_run("p1", "codex-1", claude_options()),
        cx,
    );
    harness.click("allow-once-p1", cx);
    assert_eq!(
        harness.takod.sent(method::PERMISSION_ANSWER),
        [json!({"permission": "p1", "option": "allow"})]
    );
    assert!(harness.is_on_screen("prompt-p1", cx));
}

#[gpui::test]
fn deny_sends_reject_once_or_else_reject_always(cx: &mut TestAppContext) {
    let harness = open_api_session(vec![listed_arm("codex-1", "codex", true)], cx);
    ask(
        &harness,
        asked_to_run("p1", "codex-1", claude_options()),
        cx,
    );
    let only_always = json!([
        {"optionId": "approved", "name": "Yes", "kind": "allow_once"},
        {"optionId": "abort", "name": "No, and stop", "kind": "reject_always"},
    ]);
    ask(&harness, asked_to_run("p2", "codex-1", only_always), cx);
    harness.click("deny-p1", cx);
    harness.click("deny-p2", cx);
    assert_eq!(
        harness.takod.sent(method::PERMISSION_ANSWER),
        [
            json!({"permission": "p1", "option": "reject"}),
            json!({"permission": "p2", "option": "abort"}),
        ]
    );
}

#[gpui::test]
fn permission_closed_removes_the_prompt(cx: &mut TestAppContext) {
    let harness = open_api_session(vec![listed_arm("codex-1", "codex", true)], cx);
    ask(
        &harness,
        asked_to_run("p1", "codex-1", claude_options()),
        cx,
    );
    close(&harness, "p1", cx);
    assert!(!harness.is_on_screen("prompt-p1", cx));
}

#[gpui::test]
fn an_answer_to_a_closed_prompt_removes_it(cx: &mut TestAppContext) {
    let harness = open_api_session(vec![listed_arm("codex-1", "codex", true)], cx);
    ask(
        &harness,
        asked_to_run("p1", "codex-1", claude_options()),
        cx,
    );
    harness.takod.fail_with(
        method::PERMISSION_ANSWER,
        RpcError::not_found("permission", "p1"),
    );
    harness.click("allow-once-p1", cx);
    assert!(!harness.is_on_screen("prompt-p1", cx));
    assert!(!harness.is_on_screen("composer-error", cx));
}

#[gpui::test]
fn the_chip_and_sidebar_dots_show_while_a_prompt_is_open(cx: &mut TestAppContext) {
    let harness = open_api_session(
        vec![
            listed_arm("codex-1", "codex", true),
            listed_arm("claude-code-1", "claude-code", true),
        ],
        cx,
    );
    assert!(!harness.is_on_screen("prompt-dot-claude-code-1", cx));
    ask(
        &harness,
        asked_to_run("p1", "claude-code-1", claude_options()),
        cx,
    );
    assert!(harness.is_on_screen("prompt-dot-claude-code-1", cx));
    assert!(!harness.is_on_screen("prompt-dot-codex-1", cx));
    assert!(!harness.is_on_screen("prompt-p1", cx));
    assert!(harness.is_on_screen("asking-api", cx));
    close(&harness, "p1", cx);
    assert!(!harness.is_on_screen("prompt-dot-claude-code-1", cx));
    assert!(!harness.is_on_screen("asking-api", cx));
}

fn in_state(id: &str, folder: &str, state: SessionState) -> SessionSummary {
    SessionSummary {
        state,
        ..session(id, folder)
    }
}

fn change_state(harness: &Harness, session: &str, state: &str, cx: &mut TestAppContext) {
    harness.takod.notify_app(
        method::SESSION_STATE,
        Some(json!({"session": session, "state": state})),
    );
    cx.run_until_parked();
}

#[gpui::test]
fn the_sidebar_moves_a_session_through_each_group(cx: &mut TestAppContext) {
    let takod = FakeTakod::new();
    takod.set_sessions(vec![session("api", API_FOLDER)]);
    let harness = Harness::start_with(cx, takod, true);
    assert!(harness.is_on_screen("done-api", cx));
    assert!(!harness.is_on_screen("group-needs-you", cx));
    assert!(!harness.is_on_screen("group-running", cx));
    change_state(&harness, "api", "running", cx);
    assert!(harness.is_on_screen("running-api", cx));
    assert!(!harness.is_on_screen("group-done", cx));
    change_state(&harness, "api", "needs_you", cx);
    assert!(harness.is_on_screen("needs-you-api", cx));
    assert!(!harness.is_on_screen("group-running", cx));
    change_state(&harness, "api", "done", cx);
    assert!(harness.is_on_screen("done-api", cx));
    assert!(!harness.is_on_screen("group-needs-you", cx));
}

#[gpui::test]
fn a_late_app_groups_sessions_from_the_list(cx: &mut TestAppContext) {
    let takod = FakeTakod::new();
    takod.set_sessions(vec![
        in_state("api", API_FOLDER, SessionState::NeedsYou),
        in_state("web", WEB_FOLDER, SessionState::Running),
    ]);
    takod.set_reply(
        method::PERMISSION_LIST,
        json!({"permissions": [asked_to_run("p1", "codex-1", claude_options())]}),
    );
    let harness = Harness::start_with(cx, takod, true);
    assert!(harness.is_on_screen("needs-you-api", cx));
    assert!(harness.is_on_screen("running-web", cx));
    assert!(!harness.is_on_screen("group-done", cx));
    assert_eq!(harness.takod.sent(method::PERMISSION_LIST), [json!({})]);
}

fn pause(harness: &Harness, arm: &str, cx: &mut TestAppContext) {
    harness.takod.notify_app(
        method::ARM_PAUSED,
        Some(json!({"arm": arm, "agent": "codex", "until": "2026-12-20T14:00:00Z"})),
    );
    cx.run_until_parked();
}

fn resume(harness: &Harness, arm: &str, cx: &mut TestAppContext) {
    harness
        .takod
        .notify_app(method::ARM_RESUMED, Some(json!({"arm": arm})));
    cx.run_until_parked();
}

fn send_your_prompt(harness: &Harness, arm: &str, text: &str, cx: &mut TestAppContext) {
    harness.takod.notify_app(
        method::ARM_UPDATE,
        Some(json!({
            "arm": arm,
            "update": {
                "sessionUpdate": "user_message_chunk",
                "content": {"type": "text", "text": text},
            },
        })),
    );
    cx.run_until_parked();
}

#[gpui::test]
fn a_pause_shows_on_the_card_until_the_arm_resumes(cx: &mut TestAppContext) {
    let harness = open_api_session(vec![listed_arm("codex-1", "codex", false)], cx);
    harness.hover("arm-chip-codex-1", cx);
    assert!(!harness.is_on_screen("paused-codex-1", cx));
    pause(&harness, "codex-1", cx);
    assert!(harness.is_on_screen("paused-codex-1", cx));
    resume(&harness, "codex-1", cx);
    assert!(!harness.is_on_screen("paused-codex-1", cx));
}

#[gpui::test]
fn your_prompt_to_a_paused_arm_waits_for_the_limit(cx: &mut TestAppContext) {
    let harness = open_api_session(vec![listed_arm("codex-1", "codex", false)], cx);
    pause(&harness, "codex-1", cx);
    assert!(!harness.is_on_screen("waits-codex-1", cx));
    send_your_prompt(&harness, "codex-1", "Add a test.", cx);
    assert!(harness.is_on_screen("entry-3", cx));
    assert!(harness.is_on_screen("waits-codex-1", cx));
    assert!(harness.is_on_screen("entry-4", cx));
    resume(&harness, "codex-1", cx);
    assert!(!harness.is_on_screen("waits-codex-1", cx));
    assert!(!harness.is_on_screen("entry-4", cx));
}

#[gpui::test]
fn the_turn_starting_drops_the_wait(cx: &mut TestAppContext) {
    let harness = open_api_session(vec![listed_arm("codex-1", "codex", false)], cx);
    pause(&harness, "codex-1", cx);
    send_your_prompt(&harness, "codex-1", "Add a test.", cx);
    harness.takod.notify_app(
        method::ARM_UPDATE,
        Some(json!({
            "arm": "codex-1",
            "update": {
                "sessionUpdate": "agent_message_chunk",
                "content": {"type": "text", "text": "On it."},
            },
        })),
    );
    cx.run_until_parked();
    assert!(!harness.is_on_screen("waits-codex-1", cx));
    assert!(harness.is_on_screen("entry-4", cx));
}

#[gpui::test]
fn a_late_app_gets_the_pause_from_session_get(cx: &mut TestAppContext) {
    let mut paused = listed_arm("codex-1", "codex", false);
    paused["paused"] = json!({"agent": "codex", "until": null});
    let agents = vec![ready_agent("codex")];
    let harness = open_api_session_with(vec![paused], agents, cx);
    harness.hover("arm-chip-codex-1", cx);
    assert!(harness.is_on_screen("paused-codex-1", cx));
    let state = harness
        .window(cx)
        .read_with(cx, |workspace, cx| {
            let view = workspace.session_view().read(cx);
            view.chip_state(&ArmId("codex-1".to_string()), cx)
        })
        .unwrap();
    assert_eq!(
        state.as_deref(),
        Some("Paused: Codex limit. Tries again soon")
    );
}

fn asked_with_rules(
    suggested: serde_json::Value,
    repo_folder: Option<&str>,
    options: serde_json::Value,
) -> serde_json::Value {
    let mut asked = asked_to_run("p1", "codex-1", options);
    asked["suggested"] = suggested;
    asked["repo_folder"] = json!(repo_folder);
    asked
}

fn open_rule_editor(asked: serde_json::Value, cx: &mut TestAppContext) -> Harness {
    let harness = open_api_session(vec![listed_arm("codex-1", "codex", true)], cx);
    ask(&harness, asked, cx);
    harness.click("always-allow-p1", cx);
    harness
}

fn rule_added(scope: &str, folder: Option<&str>, rule: &str) -> serde_json::Value {
    json!({"scope": scope, "folder": folder, "list": "allow", "rule": rule})
}

#[gpui::test]
fn always_allow_opens_the_editor_with_each_suggested_rule(cx: &mut TestAppContext) {
    let harness = open_rule_editor(
        asked_with_rules(
            json!(["run(pnpm test *)", "run(git status *)"]),
            None,
            claude_options(),
        ),
        cx,
    );
    assert!(harness.is_on_screen("rule-field-p1-0", cx));
    assert!(harness.is_on_screen("rule-field-p1-1", cx));
    assert!(harness.is_on_screen("scope-global-p1", cx));
    assert!(!harness.is_on_screen("scope-repo-p1", cx));
    assert!(harness.takod.sent(method::PERMISSION_RULE_ADD).is_empty());
}

#[gpui::test]
fn add_and_allow_adds_each_rule_then_answers_allow_once(cx: &mut TestAppContext) {
    let harness = open_rule_editor(
        asked_with_rules(
            json!(["run(pnpm test *)", "run(git status *)"]),
            None,
            claude_options(),
        ),
        cx,
    );
    harness.click("add-and-allow-p1", cx);
    assert_eq!(
        harness.takod.sent(method::PERMISSION_RULE_ADD),
        [
            rule_added("global", None, "run(pnpm test *)"),
            rule_added("global", None, "run(git status *)"),
        ]
    );
    assert_eq!(
        harness.takod.sent(method::PERMISSION_ANSWER),
        [json!({"permission": "p1", "option": "allow"})]
    );
    assert_eq!(
        harness.takod.calls().last().copied(),
        Some(method::PERMISSION_ANSWER)
    );
    assert!(!harness.is_on_screen("rule-field-p1-0", cx));
}

#[gpui::test]
fn repo_adds_the_rule_to_the_session_folder(cx: &mut TestAppContext) {
    let harness = open_rule_editor(
        asked_with_rules(
            json!(["run(pnpm test *)"]),
            Some(API_FOLDER),
            claude_options(),
        ),
        cx,
    );
    harness.click("scope-repo-p1", cx);
    harness.click("add-and-allow-p1", cx);
    assert_eq!(
        harness.takod.sent(method::PERMISSION_RULE_ADD),
        [rule_added("repo", Some(API_FOLDER), "run(pnpm test *)")]
    );
}

#[gpui::test]
fn an_edited_rule_is_the_rule_tako_adds(cx: &mut TestAppContext) {
    let harness = open_rule_editor(
        asked_with_rules(json!(["run(pnpm test *)"]), None, claude_options()),
        cx,
    );
    harness.click("rule-field-p1-0", cx);
    let window = harness.window(cx);
    cx.simulate_keystrokes(window.into(), "cmd-a");
    cx.simulate_input(window.into(), "run(pnpm *)");
    cx.run_until_parked();
    harness.click("add-and-allow-p1", cx);
    assert_eq!(
        harness.takod.sent(method::PERMISSION_RULE_ADD),
        [rule_added("global", None, "run(pnpm *)")]
    );
}

#[gpui::test]
fn a_bad_rule_shows_in_its_field_and_sends_no_answer(cx: &mut TestAppContext) {
    let harness = open_rule_editor(
        asked_with_rules(json!(["run(pnpm test *"]), None, claude_options()),
        cx,
    );
    harness.takod.fail_with(
        method::PERMISSION_RULE_ADD,
        RpcError::bad_rule("run(pnpm test *", "a rule ends with )"),
    );
    harness.click("add-and-allow-p1", cx);
    assert!(harness.is_on_screen("rule-error-p1-0", cx));
    assert!(harness.is_on_screen("rule-field-p1-0", cx));
    assert!(harness.takod.sent(method::PERMISSION_ANSWER).is_empty());
    assert!(!harness.is_on_screen("composer-error", cx));
}

#[gpui::test]
fn a_rule_with_hidden_characters_says_so_until_you_remove_them(cx: &mut TestAppContext) {
    let harness = open_rule_editor(
        asked_with_rules(
            json!(["run(pnpm test *)", "run(git\u{200b} status *)"]),
            None,
            claude_options(),
        ),
        cx,
    );
    assert!(!harness.is_on_screen("rule-hidden-characters-p1-0", cx));
    assert!(harness.is_on_screen("rule-hidden-characters-p1-1", cx));
    harness.click("rule-field-p1-1", cx);
    let window = harness.window(cx);
    cx.simulate_keystrokes(window.into(), "cmd-a");
    cx.simulate_input(window.into(), "run(git status *)");
    cx.run_until_parked();
    assert!(!harness.is_on_screen("rule-hidden-characters-p1-1", cx));
}

#[gpui::test]
fn the_error_of_a_bad_rule_shows_hidden_characters(cx: &mut TestAppContext) {
    let rule = "run(git\u{200b} *";
    let harness = open_rule_editor(asked_with_rules(json!([rule]), None, claude_options()), cx);
    harness.takod.fail_with(
        method::PERMISSION_RULE_ADD,
        RpcError::bad_rule(rule, "a rule ends with )"),
    );
    harness.click("add-and-allow-p1", cx);
    let error = harness.window(cx).read_with(cx, |workspace, cx| {
        let view = workspace.session_view().read(cx);
        let editor = view
            .rule_editor(&tako_protocol::permission::PermissionId("p1".to_string()))
            .unwrap();
        editor.fields[0].error.clone()
    });
    assert_eq!(
        error.unwrap().as_deref(),
        Some("The rule run(git<U+200B> * doesn't parse: a rule ends with )")
    );
}

#[gpui::test]
fn an_untrusted_repo_shows_in_the_field(cx: &mut TestAppContext) {
    let harness = open_rule_editor(
        asked_with_rules(
            json!(["run(pnpm test *)"]),
            Some(API_FOLDER),
            claude_options(),
        ),
        cx,
    );
    harness.takod.fail_with(
        method::PERMISSION_RULE_ADD,
        RpcError::not_trusted(std::path::Path::new(API_FOLDER), RepoOrFolder::Repo),
    );
    harness.click("scope-repo-p1", cx);
    harness.click("add-and-allow-p1", cx);
    assert!(harness.is_on_screen("rule-error-p1-0", cx));
    assert!(harness.takod.sent(method::PERMISSION_ANSWER).is_empty());
}

#[gpui::test]
fn cancel_closes_the_editor_and_sends_nothing(cx: &mut TestAppContext) {
    let harness = open_rule_editor(
        asked_with_rules(json!(["run(pnpm test *)"]), None, claude_options()),
        cx,
    );
    harness.click("cancel-rules-p1", cx);
    assert!(!harness.is_on_screen("rule-field-p1-0", cx));
    assert!(harness.is_on_screen("prompt-p1", cx));
    assert!(harness.takod.sent(method::PERMISSION_RULE_ADD).is_empty());
    assert!(harness.takod.sent(method::PERMISSION_ANSWER).is_empty());
}

#[gpui::test]
fn always_allow_is_off_with_no_one_time_yes(cx: &mut TestAppContext) {
    let only_always = json!([
        {"optionId": "allow_always", "name": "Always allow", "kind": "allow_always"},
        {"optionId": "reject", "name": "Reject", "kind": "reject_once"},
    ]);
    let harness = open_rule_editor(
        asked_with_rules(json!(["run(pnpm test *)"]), None, only_always),
        cx,
    );
    assert!(harness.is_on_screen("always-allow-p1", cx));
    assert!(!harness.is_on_screen("rule-field-p1-0", cx));
}

fn arm_in_mode(arm: &str, agent: &str, grayed_out: serde_json::Value) -> serde_json::Value {
    let mut listed = listed_arm(arm, agent, false);
    listed["mode"] = json!({
        "arm": arm,
        "mode": "ask",
        "grayed_out": grayed_out,
        "reason": null,
        "deny_warning": null,
    });
    listed
}

fn no_full_access(arm: &str) -> serde_json::Value {
    json!([{"mode": "full_access", "reason": format!("{arm} doesn't offer the mode Full access.")}])
}

fn shown_mode(harness: &Harness, cx: &mut TestAppContext) -> Option<PermissionMode> {
    harness
        .window(cx)
        .read_with(cx, |workspace, cx| {
            workspace.session_view().read(cx).shown_mode(cx)
        })
        .unwrap()
}

fn chip_mode_note(harness: &Harness, arm: &str, cx: &mut TestAppContext) -> Option<String> {
    let arm = ArmId(arm.to_string());
    harness
        .window(cx)
        .read_with(cx, |workspace, cx| {
            workspace.session_view().read(cx).chip_mode_note(&arm, cx)
        })
        .unwrap()
}

fn pick_mode(harness: &Harness, option: &'static str, cx: &mut TestAppContext) {
    harness.click("mode-picker", cx);
    harness.click(option, cx);
}

#[gpui::test]
fn the_header_shows_the_sessions_mode(cx: &mut TestAppContext) {
    let harness = open_api_session(vec![arm_in_mode("codex-1", "codex", json!([]))], cx);
    assert!(harness.is_on_screen("mode-picker", cx));
    assert_eq!(shown_mode(&harness, cx), Some(PermissionMode::Ask));
    assert_eq!(
        chip_mode_note(&harness, "codex-1", cx).as_deref(),
        Some("Ask")
    );
}

#[gpui::test]
fn picking_a_mode_sends_session_set_mode(cx: &mut TestAppContext) {
    let harness = open_api_session(vec![arm_in_mode("codex-1", "codex", json!([]))], cx);
    pick_mode(&harness, "mode-option-accept-edits", cx);
    assert_eq!(
        harness.takod.sent(method::SESSION_SET_MODE),
        [json!({"session": "api", "mode": "accept_edits"})]
    );
    assert_eq!(shown_mode(&harness, cx), Some(PermissionMode::AcceptEdits));
}

#[gpui::test]
fn a_mode_every_arm_grays_out_cant_be_picked_and_says_why(cx: &mut TestAppContext) {
    let harness = open_api_session(
        vec![arm_in_mode("codex-1", "codex", no_full_access("codex"))],
        cx,
    );
    harness.click("mode-picker", cx);
    assert!(harness.is_on_screen("mode-option-note-full-access", cx));
    assert!(!harness.is_on_screen("mode-option-note-ask", cx));
    harness.click("mode-option-full-access", cx);
    assert!(harness.takod.sent(method::SESSION_SET_MODE).is_empty());
    assert_eq!(shown_mode(&harness, cx), Some(PermissionMode::Ask));
}

#[gpui::test]
fn a_mode_one_arm_grays_out_can_be_picked_and_says_which_arm_keeps_its_mode(
    cx: &mut TestAppContext,
) {
    let harness = open_api_session(
        vec![
            arm_in_mode("codex-1", "codex", no_full_access("codex")),
            arm_in_mode("claude-code-1", "claude-code", json!([])),
        ],
        cx,
    );
    harness.click("mode-picker", cx);
    assert!(harness.is_on_screen("mode-option-note-full-access", cx));
    harness.click("mode-option-full-access", cx);
    assert_eq!(
        harness.takod.sent(method::SESSION_SET_MODE),
        [json!({"session": "api", "mode": "full_access"})]
    );
}

#[gpui::test]
fn auto_review_and_full_access_show_the_deny_warning(cx: &mut TestAppContext) {
    let mut codex = arm_in_mode("codex-1", "codex", json!([]));
    codex["mode"]["deny_warning"] = json!("No deny rules reach Codex in this mode");
    let harness = open_api_session(vec![codex], cx);
    harness.click("mode-picker", cx);
    assert!(harness.is_on_screen("mode-option-note-auto-review", cx));
    assert!(harness.is_on_screen("mode-option-note-full-access", cx));
    assert!(!harness.is_on_screen("mode-option-note-accept-edits", cx));
}

#[gpui::test]
fn before_any_arm_the_next_arms_agent_grays_out_modes(cx: &mut TestAppContext) {
    let harness = open_api_session(Vec::new(), cx);
    harness.click("mode-picker", cx);
    assert!(harness.is_on_screen("mode-option-note-read-only", cx));
    assert!(!harness.is_on_screen("mode-option-note-ask", cx));
}

#[gpui::test]
fn each_arms_outcome_shows_on_its_card(cx: &mut TestAppContext) {
    let mut working = arm_in_mode("claude-code-1", "claude-code", json!([]));
    working["in_turn"] = json!(true);
    let harness = open_api_session(
        vec![
            arm_in_mode("codex-1", "codex", json!([])),
            working,
            arm_in_mode("gemini-1", "gemini", json!([])),
        ],
        cx,
    );
    harness.takod.set_reply(
        method::SESSION_SET_MODE,
        json!({"arms": [
            {"arm": "codex-1", "outcome": "not_offered", "reason": "Codex doesn't list `never`."},
            {"arm": "claude-code-1", "outcome": "after_turn", "reason": null},
            {"arm": "gemini-1", "outcome": "failed", "reason": "The agent refused the mode."},
        ]}),
    );
    pick_mode(&harness, "mode-option-accept-edits", cx);
    harness.hover("arm-chip-codex-1", cx);
    assert!(harness.is_on_screen("chip-mode-codex-1", cx));
    assert_eq!(
        chip_mode_note(&harness, "codex-1", cx).as_deref(),
        Some("Codex doesn't list `never`.")
    );
    assert_eq!(
        chip_mode_note(&harness, "claude-code-1", cx).as_deref(),
        Some(labels::SWITCHES_AFTER_TURN)
    );
    assert_eq!(
        chip_mode_note(&harness, "gemini-1", cx).as_deref(),
        Some("The agent refused the mode.")
    );
}

#[gpui::test]
fn a_mode_no_arm_offers_keeps_the_old_mode_and_shows_the_error(cx: &mut TestAppContext) {
    let harness = open_api_session(vec![arm_in_mode("codex-1", "codex", json!([]))], cx);
    harness.takod.fail_with(
        method::SESSION_SET_MODE,
        RpcError::mode_not_offered(PermissionMode::ReadOnly),
    );
    pick_mode(&harness, "mode-option-read-only", cx);
    assert!(harness.is_on_screen("header-error", cx));
    assert!(!harness.is_on_screen("composer-error", cx));
    assert_eq!(shown_mode(&harness, cx), Some(PermissionMode::Ask));
}

fn arm_on_model(arm: &str, model: &str, effort: Option<&str>) -> serde_json::Value {
    let mut listed = listed_arm(arm, "claude-code", false);
    listed["model"] = json!({
        "arm": arm,
        "agent": "claude-code",
        "model": model,
        "effort": effort,
        "from": "session",
        "reason": null,
        "grayed_out": [],
    });
    listed
}

fn agents_with_models() -> serde_json::Value {
    let mut claude = ready_agent("claude-code");
    claude["models"] = json!(["opus", "sonnet"]);
    claude["grayed_out_models"] =
        json!([{"model": "haiku", "reason": "Claude Code doesn't list haiku."}]);
    claude["efforts"] = json!([{"model": "sonnet", "efforts": ["low", "medium", "high"]}]);
    let mut codex = ready_agent("codex");
    codex["state"] = json!("not_installed");
    codex["reason"] = json!("Codex needs Node. Install it, then try again.");
    json!({"agents": [claude, codex]})
}

fn open_model_session(
    model: serde_json::Value,
    arms: Vec<serde_json::Value>,
    cx: &mut TestAppContext,
) -> Harness {
    let harness = open_api_session(arms.clone(), cx);
    let mut info = api_session(arms);
    info["model"] = model;
    harness
        .takod
        .set_reply(method::AGENT_LIST, agents_with_models());
    harness
        .takod
        .notify_app(method::SESSION_CHANGED, Some(info));
    cx.run_until_parked();
    harness.click("model-button", cx);
    harness
}

fn chip_model_label(harness: &Harness, arm: &str, cx: &mut TestAppContext) -> Option<String> {
    let arm = ArmId(arm.to_string());
    harness
        .window(cx)
        .read_with(cx, |workspace, cx| {
            workspace.session_view().read(cx).chip_model_label(&arm, cx)
        })
        .unwrap()
}

fn model_button_label(harness: &Harness, cx: &mut TestAppContext) -> Option<String> {
    harness
        .window(cx)
        .read_with(cx, |workspace, cx| {
            workspace.session_view().read(cx).model_button_label(cx)
        })
        .unwrap()
}

#[gpui::test]
fn each_card_shows_its_arms_model_effort_and_level(cx: &mut TestAppContext) {
    let mut yours = arm_on_model("claude-code-2", "opus", None);
    yours["model"]["from"] = json!("you");
    let harness = open_api_session(
        vec![arm_on_model("claude-code-1", "sonnet", Some("low")), yours],
        cx,
    );
    harness.hover("arm-chip-claude-code-1", cx);
    assert!(harness.is_on_screen("chip-model-claude-code-1", cx));
    assert_eq!(
        chip_model_label(&harness, "claude-code-1", cx).as_deref(),
        Some("sonnet · low · from the session")
    );
    assert_eq!(
        chip_model_label(&harness, "claude-code-2", cx).as_deref(),
        Some("opus · your default")
    );
}

#[gpui::test]
fn the_card_and_the_button_show_a_models_name_once_the_agent_reports_it(cx: &mut TestAppContext) {
    let arms = vec![arm_on_model("claude-code-1", "sonnet", Some("low"))];
    let harness = open_api_session(arms.clone(), cx);
    let mut info = api_session(arms);
    info["model"] = json!({"name": "sonnet"});
    harness
        .takod
        .notify_app(method::SESSION_CHANGED, Some(info));
    cx.run_until_parked();
    assert_eq!(model_button_label(&harness, cx).as_deref(), Some("sonnet"));
    let mut claude = ready_agent("claude-code");
    claude["model_names"] = json!({"sonnet": "Sonnet 5.5"});
    harness
        .takod
        .notify_app(method::AGENT_CHANGED, Some(claude));
    cx.run_until_parked();
    assert_eq!(
        model_button_label(&harness, cx).as_deref(),
        Some("Sonnet 5.5")
    );
    assert_eq!(
        chip_model_label(&harness, "claude-code-1", cx).as_deref(),
        Some("Sonnet 5.5 · low · from the session")
    );
}

#[gpui::test]
fn the_model_button_lists_agents_models_and_efforts_and_says_why_one_is_grayed_out(
    cx: &mut TestAppContext,
) {
    let harness = open_model_session(json!(null), Vec::new(), cx);
    assert!(harness.calls_to(method::AGENT_LIST) >= 2);
    for row in [
        "model-agent-claude-code",
        "model-name-default",
        "model-name-sonnet",
        "model-effort-default",
        "model-picker-note",
    ] {
        assert!(harness.is_on_screen(row, cx), "{row} isn't on screen");
    }
    assert!(harness.is_on_screen("model-name-haiku-note", cx));
    assert!(harness.is_on_screen("model-agent-codex-note", cx));
    assert!(!harness.is_on_screen("model-name-sonnet-note", cx));
    assert!(!harness.is_on_screen("model-clear", cx));
    harness.click("model-name-haiku", cx);
    harness.click("model-agent-codex", cx);
    assert!(harness.takod.sent(method::SESSION_SET_MODEL).is_empty());
}

#[gpui::test]
fn a_long_list_of_models_scrolls_inside_the_window(cx: &mut TestAppContext) {
    let harness = open_model_session(json!(null), Vec::new(), cx);
    let mut claude = ready_agent("claude-code");
    let mut models: Vec<String> = (0..60).map(|number| format!("model-{number}")).collect();
    models.push("last".to_string());
    claude["models"] = json!(models);
    harness
        .takod
        .notify_app(method::AGENT_CHANGED, Some(claude));
    cx.run_until_parked();
    let mut window = VisualTestContext::from_window(harness.window(cx).into(), cx);
    let height = window.update(|window, _| window.viewport_size().height);
    let picker = window.debug_bounds("model-picker").unwrap();
    assert!(picker.top() >= gpui::px(0.) && picker.bottom() <= height);
    let first = window.debug_bounds("model-name-default").unwrap().center();
    side_pane::scroll_at(&harness, first, -10_000., cx);
    harness.click("model-name-last", cx);
    let sent = harness.takod.sent(method::SESSION_SET_MODEL);
    assert_eq!(sent[0]["model"]["name"], "last");
}

#[gpui::test]
fn a_pick_before_any_arm_sets_the_session_model_and_the_agent_of_the_new_arm(
    cx: &mut TestAppContext,
) {
    let harness = open_model_session(json!(null), Vec::new(), cx);
    harness.click("model-name-sonnet", cx);
    assert_eq!(
        harness.takod.sent(method::SESSION_SET_MODEL),
        [json!({"session": "api", "model": {"agent": "claude-code", "name": "sonnet"}})]
    );
    assert_eq!(model_button_label(&harness, cx).as_deref(), Some("sonnet"));
    harness.click("hero-logo", cx);
    type_in_composer(&harness, "Add retry.", cx);
    let window = harness.window(cx);
    cx.simulate_keystrokes(window.into(), "enter");
    cx.run_until_parked();
    let started = harness.takod.sent(method::ARM_START);
    assert_eq!(started[0]["agent"], json!("claude-code"));
    assert_eq!(started[0]["model"], json!(null));
}

#[gpui::test]
fn a_pick_after_arms_start_leaves_running_arms_and_the_next_arm_follows(cx: &mut TestAppContext) {
    let running = arm_on_model("claude-code-1", "sonnet", Some("low"));
    let harness = open_model_session(
        json!({"agent": "claude-code", "name": "sonnet"}),
        vec![running.clone()],
        cx,
    );
    assert!(harness.is_on_screen("model-effort-low", cx));
    harness.click("model-name-opus", cx);
    assert_eq!(
        harness.takod.sent(method::SESSION_SET_MODEL),
        [json!({"session": "api", "model": {"agent": "claude-code", "name": "opus"}})]
    );
    assert_eq!(
        chip_model_label(&harness, "claude-code-1", cx).as_deref(),
        Some("sonnet · low · from the session")
    );
    let mut info = api_session(vec![
        running,
        listed_arm("claude-code-2", "claude-code", false),
    ]);
    info["model"] = json!({"agent": "claude-code", "name": "opus"});
    harness
        .takod
        .notify_app(method::SESSION_CHANGED, Some(info));
    harness.takod.notify_app(
        method::ARM_MODEL,
        Some(json!({
            "arm": "claude-code-2",
            "agent": "claude-code",
            "model": "opus",
            "effort": null,
            "from": "session",
            "reason": null,
            "grayed_out": [],
        })),
    );
    cx.run_until_parked();
    assert_eq!(
        chip_model_label(&harness, "claude-code-1", cx).as_deref(),
        Some("sonnet · low · from the session")
    );
    assert_eq!(
        chip_model_label(&harness, "claude-code-2", cx).as_deref(),
        Some("opus · from the session")
    );
}

#[gpui::test]
fn before_any_arm_the_effort_row_lists_the_efforts_the_agent_offers_for_the_model(
    cx: &mut TestAppContext,
) {
    let harness = open_model_session(
        json!({"agent": "claude-code", "name": "sonnet"}),
        Vec::new(),
        cx,
    );
    for row in [
        "model-effort-low",
        "model-effort-medium",
        "model-effort-high",
    ] {
        assert!(harness.is_on_screen(row, cx), "{row} isn't on screen");
    }
    harness.click("model-effort-high", cx);
    assert_eq!(
        harness.takod.sent(method::SESSION_SET_MODEL),
        [json!({
            "session": "api",
            "model": {"agent": "claude-code", "name": "sonnet", "effort": "high"},
        })]
    );
}

#[gpui::test]
fn an_effort_pick_keeps_the_agent_and_the_model(cx: &mut TestAppContext) {
    let harness = open_model_session(
        json!({"agent": "claude-code", "name": "sonnet"}),
        vec![arm_on_model("claude-code-1", "sonnet", Some("low"))],
        cx,
    );
    harness.click("model-effort-low", cx);
    assert_eq!(
        harness.takod.sent(method::SESSION_SET_MODEL),
        [json!({
            "session": "api",
            "model": {"agent": "claude-code", "name": "sonnet", "effort": "low"},
        })]
    );
}

#[gpui::test]
fn clear_sends_null_and_the_button_falls_back(cx: &mut TestAppContext) {
    let harness = open_model_session(
        json!({"agent": "claude-code", "name": "sonnet", "effort": "low"}),
        Vec::new(),
        cx,
    );
    assert_eq!(
        model_button_label(&harness, cx).as_deref(),
        Some("sonnet · low")
    );
    harness.click("model-clear", cx);
    assert_eq!(
        harness.takod.sent(method::SESSION_SET_MODEL),
        [json!({"session": "api", "model": null})]
    );
    assert_eq!(
        model_button_label(&harness, cx).as_deref(),
        Some(labels::AGENTS_DEFAULT_MODEL)
    );
}

#[gpui::test]
fn a_model_error_shows_next_to_the_composer(cx: &mut TestAppContext) {
    let harness = open_model_session(json!(null), Vec::new(), cx);
    harness.takod.fail_with(
        method::SESSION_SET_MODEL,
        RpcError::new(code::NOT_FOUND, "No session named api."),
    );
    harness.click("model-name-sonnet", cx);
    assert!(harness.is_on_screen("model-error", cx));
    assert!(!harness.is_on_screen("composer-error", cx));
    assert_eq!(
        model_button_label(&harness, cx).as_deref(),
        Some(labels::AGENTS_DEFAULT_MODEL)
    );
}
