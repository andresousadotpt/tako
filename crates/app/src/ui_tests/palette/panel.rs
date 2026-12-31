use std::iter;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{Modifiers, MouseButton, VisualTestContext, WindowHandle, point, px};

use tako_protocol::file::{FileWithText, LineWithText};
use tako_protocol::language_server::TextPlace;

use super::*;
use crate::editor::question::{Leaving, Unsaved};
use crate::palette::panel::{PalettePanel, window_options};
use crate::palette::rows::Pick;
use crate::palette::view::{PickRow, WAIT_FOR_FILES};
use crate::shortcut::fake::FakeHost;
use crate::ui_tests::shortcut::{give_tako_shortcuts, press_the_shortcut, use_another_app};

struct OverAnotherApp {
    harness: Harness,
    host: Rc<FakeHost>,
}

impl OverAnotherApp {
    fn start(takod: Arc<FakeTakod>, cx: &mut TestAppContext) -> OverAnotherApp {
        let host = Rc::new(FakeHost::default());
        give_tako_shortcuts(&host, cx);
        let harness = Harness::start_with(cx, takod, true);
        OverAnotherApp { harness, host }
    }

    fn with_the_window_open(takod: Arc<FakeTakod>, cx: &mut TestAppContext) -> OverAnotherApp {
        let app = OverAnotherApp::start(takod, cx);
        use_another_app(&app.harness, cx);
        app.press_the_shortcut(cx);
        app
    }

    fn with_the_window_closed(takod: Arc<FakeTakod>, cx: &mut TestAppContext) -> OverAnotherApp {
        let app = OverAnotherApp::start(takod, cx);
        press(&app.harness, "cmd-w", cx);
        app.press_the_shortcut(cx);
        app
    }

    fn press_the_shortcut(&self, cx: &mut TestAppContext) {
        press_the_shortcut(&self.host, cx);
    }

    fn panel(&self, cx: &mut TestAppContext) -> WindowHandle<PalettePanel> {
        cx.update(|cx| shell::panel(cx))
            .expect("the panel isn't open")
    }

    fn is_open(&self, cx: &mut TestAppContext) -> bool {
        cx.update(|cx| shell::panel(cx)).is_some()
    }

    fn press(&self, keys: &str, cx: &mut TestAppContext) {
        let panel = self.panel(cx);
        cx.simulate_keystrokes(panel.into(), keys);
        cx.run_until_parked();
    }

    fn type_text(&self, text: &str, cx: &mut TestAppContext) {
        let panel = self.panel(cx);
        cx.simulate_input(panel.into(), text);
        cx.run_until_parked();
    }

    fn read<T>(
        &self,
        cx: &mut TestAppContext,
        read: impl FnOnce(&crate::palette::view::PaletteView, &gpui::App) -> T,
    ) -> T {
        self.panel(cx)
            .read_with(cx, |panel, cx| read(panel.view().read(cx), cx))
            .unwrap()
    }

    fn lists_the_action(&self, name: &str, cx: &mut TestAppContext) -> bool {
        self.read(cx, |palette, _| {
            let mut rows = palette.groups().iter().flat_map(|group| &group.rows);
            rows.any(|row| matches!(&row.pick, Pick::Action(action) if action.0.name == name))
        })
    }

    fn run(&self, title: &str, cx: &mut TestAppContext) {
        self.type_text(title, cx);
        let selected = self.read(cx, |palette, _| {
            palette.selected_row().map(|row| row.title.clone())
        });
        assert_eq!(selected.as_deref(), Some(title));
        self.press("enter", cx);
    }

    fn leave(&self, cx: &mut TestAppContext) {
        let panel = self.panel(cx);
        VisualTestContext::from_window(panel.into(), cx).deactivate_window();
        cx.run_until_parked();
    }
}

fn window_is_open(cx: &mut TestAppContext) -> bool {
    cx.update(|cx| shell::window(cx)).is_some()
}

fn has_a_file_search_that_never_ends() -> Arc<FakeTakod> {
    let takod = two_sessions();
    takod.close_on(method::FILE_FIND);
    takod
}

#[gpui::test]
fn in_another_app_the_panel_opens_and_the_window_stays_as_it_is(cx: &mut TestAppContext) {
    let app = OverAnotherApp::with_the_window_open(two_sessions(), cx);
    assert!(app.is_open(cx));
    assert_eq!(app.host.shadows_removed.get(), 1);
    assert!(!is_open(&app.harness, cx));
    assert_eq!(app.harness.selection(cx), Selection::Home);
}

#[gpui::test]
fn the_panel_shows_only_once_it_is_on_its_screen(cx: &mut TestAppContext) {
    let app = OverAnotherApp::with_the_window_open(two_sessions(), cx);
    let panel = app.panel(cx);
    cx.update(|cx| {
        assert!(!window_options(cx).show);
        assert_eq!(cx.active_window(), Some(panel.into()));
    });
}

#[gpui::test]
fn the_shortcut_closes_the_panel_and_it_opens_empty_again(cx: &mut TestAppContext) {
    let app = OverAnotherApp::with_the_window_open(two_sessions(), cx);
    app.type_text("notes", cx);
    app.press_the_shortcut(cx);
    assert!(!app.is_open(cx));
    assert_eq!(cx.windows().len(), 1);
    app.press_the_shortcut(cx);
    assert_eq!(app.read(cx, |palette, cx| palette.query(cx)), "");
}

#[gpui::test]
fn esc_and_cmd_k_close_the_panel(cx: &mut TestAppContext) {
    let app = OverAnotherApp::with_the_window_open(two_sessions(), cx);
    for keys in ["escape", "cmd-k"] {
        app.press(keys, cx);
        assert!(!app.is_open(cx), "{keys}");
        assert!(!is_open(&app.harness, cx), "{keys}");
        app.press_the_shortcut(cx);
    }
}

#[gpui::test]
fn cmd_w_closes_only_the_panel(cx: &mut TestAppContext) {
    let app = OverAnotherApp::with_the_window_open(two_sessions(), cx);
    app.press("cmd-w", cx);
    assert!(!app.is_open(cx));
    assert!(window_is_open(cx));
}

#[gpui::test]
fn cmd_q_quits_with_the_window_closed(cx: &mut TestAppContext) {
    let app = OverAnotherApp::with_the_window_closed(two_sessions(), cx);
    app.press("cmd-q", cx);
    assert_eq!(app.harness.quits.get(), 1);
}

#[gpui::test]
fn a_click_next_to_the_card_closes_the_panel(cx: &mut TestAppContext) {
    let app = OverAnotherApp::with_the_window_open(two_sessions(), cx);
    let mut panel = VisualTestContext::from_window(app.panel(cx).into(), cx);
    let field = panel.debug_bounds("command-palette").unwrap().origin + point(px(200.), px(20.));
    panel.simulate_click(field, Modifiers::none());
    assert!(app.is_open(cx));
    let mut panel = VisualTestContext::from_window(app.panel(cx).into(), cx);
    panel.simulate_mouse_down(point(px(5.), px(5.)), MouseButton::Left, Modifiers::none());
    assert!(!app.is_open(cx));
}

#[gpui::test]
fn the_panel_closes_when_you_go_to_another_app(cx: &mut TestAppContext) {
    let app = OverAnotherApp::with_the_window_open(two_sessions(), cx);
    app.leave(cx);
    assert!(!app.is_open(cx));
}

#[gpui::test]
fn a_task_you_sent_starts_also_when_you_leave_at_once(cx: &mut TestAppContext) {
    let app = OverAnotherApp::with_the_window_open(has_a_file_search_that_never_ends(), cx);
    app.panel(cx)
        .update(cx, |panel, window, cx| {
            let view = panel.view().clone();
            view.update(cx, |palette, cx| palette.type_text(TASK, window, cx));
            window.dispatch_action(Box::new(PickRow), cx);
        })
        .unwrap();
    app.leave(cx);
    assert!(app.is_open(cx));
    cx.executor().advance_clock(WAIT_FOR_FILES);
    cx.run_until_parked();
    assert!(!app.is_open(cx));
    assert_eq!(app.harness.takod.sent(method::SESSION_OPEN).len(), 1);
}

#[gpui::test]
fn the_window_opens_only_when_the_row_needs_it(cx: &mut TestAppContext) {
    let app = OverAnotherApp::with_the_window_closed(two_sessions(), cx);
    assert!(!window_is_open(cx));
    app.run("Appearance: Dark", cx);
    assert!(!app.is_open(cx));
    assert!(!window_is_open(cx));
    assert_eq!(cx.update(|cx| appearance::chosen(cx)), Appearance::Dark);
    app.press_the_shortcut(cx);
    app.run("web", cx);
    assert!(!app.is_open(cx));
    assert_eq!(
        app.harness.selection(cx),
        Selection::Session(SessionId("web".to_string()))
    );
}

#[gpui::test]
fn close_window_is_hidden_when_no_window_is_open(cx: &mut TestAppContext) {
    let app = OverAnotherApp::with_the_window_closed(two_sessions(), cx);
    assert!(!app.lists_the_action("Close window", cx));
    assert!(app.lists_the_action("Quit tako", cx));
    app.type_text("close window", cx);
    assert!(!app.lists_the_action("Close window", cx));
}

#[gpui::test]
fn close_window_closes_the_window_behind_the_other_app(cx: &mut TestAppContext) {
    let app = OverAnotherApp::with_the_window_open(two_sessions(), cx);
    assert!(app.lists_the_action("Close window", cx));
    app.run("Close window", cx);
    assert!(!window_is_open(cx));
}

#[gpui::test]
fn new_session_opens_the_window_on_its_page(cx: &mut TestAppContext) {
    let app = OverAnotherApp::start(two_sessions(), cx);
    app.harness.click("page-notes", cx);
    use_another_app(&app.harness, cx);
    app.press_the_shortcut(cx);
    app.run("New session", cx);
    assert_eq!(app.harness.selection(cx), Selection::Home);
}

#[gpui::test]
fn a_task_starts_its_arm_in_the_window(cx: &mut TestAppContext) {
    let takod = two_sessions();
    takod.set_reply(
        method::AGENT_LIST,
        json!({"agents": [ready_agent("claude-code")]}),
    );
    let mut new_session = crate::ui_tests::api_session(vec![]);
    new_session["session"] = json!("opened-3");
    takod.set_reply(method::SESSION_GET, new_session);
    let app = OverAnotherApp::with_the_window_closed(takod, cx);
    app.type_text(TASK, cx);
    app.press("enter", cx);
    assert_eq!(
        app.harness.selection(cx),
        Selection::Session(SessionId("opened-3".to_string()))
    );
    assert_eq!(started_arms(&app.harness)[0]["prompt"], TASK);
}

#[gpui::test]
fn a_folder_that_is_gone_keeps_the_panel_open(cx: &mut TestAppContext) {
    let takod = two_sessions();
    let gone = RpcError::bad_folder(std::path::Path::new(API_FOLDER));
    takod.fail_with(method::SESSION_OPEN, gone);
    let app = OverAnotherApp::with_the_window_open(takod, cx);
    app.type_text(TASK, cx);
    app.press("enter", cx);
    assert!(app.read(cx, |palette, _| palette.error().is_some()));
    assert_eq!(app.read(cx, |palette, cx| palette.query(cx)), TASK);
}

#[gpui::test]
fn with_no_known_folder_tab_asks_for_one_in_the_window(cx: &mut TestAppContext) {
    let app = OverAnotherApp::with_the_window_closed(FakeTakod::new(), cx);
    app.type_text(TASK, cx);
    app.press("tab", cx);
    assert!(!app.is_open(cx));
    assert!(is_open(&app.harness, cx));
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|_| Some(vec![PathBuf::from(API_FOLDER)]));
    cx.run_until_parked();
    press(&app.harness, "enter", cx);
    let opened = app.harness.takod.sent(method::SESSION_OPEN);
    assert_eq!(opened[0]["folders"], json!([API_FOLDER]));
}

#[gpui::test]
fn with_the_window_closed_no_session_is_on_screen(cx: &mut TestAppContext) {
    let app = OverAnotherApp::with_the_window_closed(two_sessions(), cx);
    app.type_text("add a folder", cx);
    let reason = app.read(cx, |palette, _| {
        let mut rows = palette.groups().iter().flat_map(|group| &group.rows);
        rows.find(|row| row.title == "Add a folder")
            .and_then(|row| row.detail.clone())
    });
    assert_eq!(reason.as_deref(), Some("Open a session first"));
}

#[gpui::test]
fn the_session_on_screen_counts_behind_another_app(cx: &mut TestAppContext) {
    let app = OverAnotherApp::start(two_sessions(), cx);
    show_the_api_session(&app.harness, cx);
    use_another_app(&app.harness, cx);
    app.press_the_shortcut(cx);
    app.run("Add a folder", cx);
    assert!(cx.did_prompt_for_paths());
}

#[gpui::test]
fn an_action_waits_behind_a_question_in_the_window(cx: &mut TestAppContext) {
    let app = OverAnotherApp::start(two_sessions(), cx);
    show_the_api_session(&app.harness, cx);
    app.harness
        .window(cx)
        .update(cx, |workspace, window, cx| {
            let question = workspace.save_question().clone();
            question.update(cx, |question, cx| {
                question.ask(Leaving::Window, Unsaved::default(), window, cx)
            })
        })
        .unwrap();
    use_another_app(&app.harness, cx);
    app.press_the_shortcut(cx);
    app.run("Add a folder", cx);
    assert!(!cx.did_prompt_for_paths());
}

#[gpui::test]
fn text_search_works_in_the_panel_and_opens_the_match_in_the_window(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().canonicalize().unwrap();
    std::fs::write(folder.join("net.ts"), "one\nretry\n").unwrap();
    let takod = FakeTakod::new();
    takod.set_sessions(vec![session("api", &folder.display().to_string())]);
    let mut info = crate::ui_tests::api_session(vec![]);
    info["folders"] = json!([folder]);
    takod.set_reply(method::SESSION_GET, info);
    let app = OverAnotherApp::with_the_window_closed(takod, cx);
    app.run("Text search", cx);
    assert!(app.is_open(cx));
    assert!(!window_is_open(cx));
    app.type_text("retry", cx);
    let at = TextPlace { line: 1, column: 0 };
    app.harness.takod.find_text(vec![FileWithText {
        folder: folder.clone(),
        path: PathBuf::from("net.ts"),
        repo: None,
        matches: vec![LineWithText::new(at, "retry".to_string(), iter::once(0..5))],
    }]);
    cx.run_until_parked();
    app.press("enter", cx);
    assert!(!app.is_open(cx));
    let caret = app
        .harness
        .window(cx)
        .read_with(cx, |workspace, cx| {
            let editor = workspace.session_view().read(cx).editor().read(cx);
            let file = editor.shown_file()?;
            Some(file.text.read(cx).cursor_position().line)
        })
        .unwrap();
    assert_eq!(caret, Some(1));
}

#[gpui::test]
fn the_key_of_text_search_keeps_the_panel_and_its_text(cx: &mut TestAppContext) {
    let app = OverAnotherApp::with_the_window_open(two_sessions(), cx);
    app.type_text("retry", cx);
    app.press("cmd-shift-f", cx);
    assert!(app.is_open(cx));
    assert!(!is_open(&app.harness, cx));
    assert_eq!(app.read(cx, |palette, cx| palette.query(cx)), "retry");
    let asked = app.harness.takod.sent(method::FILE_SEARCH_TEXT);
    assert_eq!(asked.last().unwrap()["limit"], json!(1000));
}

#[gpui::test]
fn the_key_of_the_symbols_keeps_the_panel_and_its_text(cx: &mut TestAppContext) {
    let app = OverAnotherApp::with_the_window_open(two_sessions(), cx);
    app.type_text("retry", cx);
    app.press("cmd-t", cx);
    assert!(app.is_open(cx));
    assert!(!is_open(&app.harness, cx));
    assert_eq!(app.read(cx, |palette, cx| palette.query(cx)), "retry");
    let shown = app.read(cx, |palette, _| palette.instead_of_rows().cloned());
    assert_eq!(shown, Some(Instead::Finding("Finding symbols…")));
}
