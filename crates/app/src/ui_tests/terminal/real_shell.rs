use std::rc::Rc;

use gpui::{AppContext, VisualTestContext, WindowHandle, size};

use super::*;
use crate::real_takod::RealTakod;
use crate::shell;

struct Shown {
    window: WindowHandle<TerminalTab>,
}

impl Shown {
    fn open(takod: &RealTakod, cx: &mut TestAppContext) -> Shown {
        cx.executor().allow_parking();
        let folder = takod.folder("api");
        let session = takod.open_session(folder.clone());
        cx.update(|cx| shell::set_up(takod.connector(), Rc::new(|_| {}), cx));
        let connection = cx.update(|cx| shell::connection(cx));
        wait_until("the list of sessions", cx, |cx| {
            cx.read_entity(&connection, |connection, _| connection.sessions_loaded())
        });
        let window = cx.open_window(size(px(900.), px(500.)), |window, cx| {
            window.activate_window();
            TerminalTab::shown_alone(connection, session, cx)
        });
        window
            .update(cx, |tab, _, cx| tab.open(folder, cx))
            .unwrap();
        Shown { window }
    }

    fn type_line(&self, line: &str, cx: &mut TestAppContext) {
        cx.simulate_input(self.window.into(), line);
        cx.simulate_keystrokes(self.window.into(), "enter");
    }

    fn wait_for_text(&self, text: &str, cx: &mut TestAppContext) {
        let tab = self.window.root(cx).unwrap();
        wait_until(text, cx, |cx| text_of(&tab, cx).contains(text));
    }

    fn wait_for(&self, selector: &'static str, cx: &mut TestAppContext) {
        let window = self.window.into();
        wait_until(selector, cx, |cx| {
            VisualTestContext::from_window(window, cx)
                .debug_bounds(selector)
                .is_some()
        });
    }
}

#[gpui::test]
fn a_real_shell_runs_commands_and_gets_the_new_size(cx: &mut TestAppContext) {
    let takod = RealTakod::start();
    let shown = Shown::open(&takod, cx);
    shown.wait_for_text("api", cx);
    shown.type_line("echo $((40 + 2)) $(stty size)", cx);
    shown.wait_for_text("42 ", cx);
    let before = text_of(&shown.window.root(cx).unwrap(), cx);

    let window = VisualTestContext::from_window(shown.window.into(), cx);
    window.simulate_resize(size(px(700.), px(300.)));
    shown.type_line("clear; echo now $(stty size)", cx);
    wait_until("the new size", cx, |cx| {
        let text = text_of(&shown.window.root(cx).unwrap(), cx);
        text.lines().any(|line| {
            line.strip_prefix("now ")
                .is_some_and(|size| !before.contains(size.trim()))
        })
    });
}

#[gpui::test]
fn a_real_shell_that_fails_keeps_its_last_screen(cx: &mut TestAppContext) {
    let takod = RealTakod::start();
    let shown = Shown::open(&takod, cx);
    shown.wait_for_text("api", cx);
    shown.type_line("echo last words; exit 3", cx);
    shown.wait_for("terminal-ended", cx);
    shown.wait_for_text("last words", cx);
}

#[gpui::test]
fn exit_closes_the_terminal(cx: &mut TestAppContext) {
    let takod = RealTakod::start();
    let shown = Shown::open(&takod, cx);
    shown.wait_for_text("api", cx);
    shown.type_line("exit", cx);
    shown.wait_for("no-terminal", cx);
}
