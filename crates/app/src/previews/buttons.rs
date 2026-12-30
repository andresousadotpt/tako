use gpui::prelude::FluentBuilder;
use gpui::{FocusHandle, InteractiveElement, Keystroke, ParentElement, Render, Styled, div};

use super::*;
use crate::focus;
use crate::parts::button::{ButtonKind, button, text_button};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const WIDTH: f32 = 760.;
const HEIGHT: f32 = 100.;

struct EveryKind {
    focus: FocusHandle,
}

impl Render for EveryKind {
    fn render(&mut self, _: &mut Window, cx: &mut Context<EveryKind>) -> impl gpui::IntoElement {
        let palette = cx.palette();
        let undo = text_button(div().id("undo"), "Undo", cx)
            .text_role(TextRole::Button, cx)
            .text_color(hsla(palette.tako_blue_text))
            .child("Undo");
        div()
            .key_context("Workspace")
            .track_focus(&self.focus)
            .map(focus::moves_everywhere)
            .size_full()
            .flex()
            .items_center()
            .gap_6()
            .px_8()
            .bg(hsla(palette.background))
            .child(button("dark", "Allow once", ButtonKind::Primary, cx))
            .child(button("border", "Always allow", ButtonKind::Secondary, cx))
            .child(
                button("lose", "Delete and lose files", ButtonKind::Secondary, cx)
                    .text_color(hsla(palette.error)),
            )
            .child(button("gray", "Create PR", ButtonKind::Disabled, cx))
            .child(undo)
            .child(button("stop", "Close and stop it", ButtonKind::Danger, cx))
    }
}

fn press_tab(times: usize, window: AnyWindowHandle, cx: &mut HeadlessAppContext) {
    for _ in 0..times {
        let tab = Keystroke::parse("tab").expect("the keystroke doesn't parse");
        cx.update_window(window, |_, window, cx| window.dispatch_keystroke(tab, cx))
            .expect("can't press Tab");
        cx.run_until_parked();
    }
}

fn after_tabs(times: usize, mode: ThemeMode) -> Picture {
    let mut cx = headless_app();
    let takod = sample_takod();
    takod.set_settings_file(appearance_setting(mode));
    let connector = Arc::new(FakeConnector::new(takod, true));
    cx.update(|cx| shell::set_up(connector, Rc::new(|_| {}), cx));
    cx.run_until_parked();
    let window = cx
        .open_window(size(px(WIDTH), px(HEIGHT)), |window, cx| {
            let focus = cx.focus_handle();
            focus.focus(window, cx);
            cx.new(|_| EveryKind { focus })
        })
        .expect("can't open the headless window");
    cx.run_until_parked();
    press_tab(times, window.into(), &mut cx);
    picture_of(&mut cx, window.into())
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn buttons_and_tab_screens() {
    let folder = output_folder();
    for (times, name) in [
        (1, "dark"),
        (2, "border"),
        (3, "lose"),
        (4, "text"),
        (5, "stop"),
    ] {
        for (mode, mode_name) in [(ThemeMode::Light, "light"), (ThemeMode::Dark, "dark")] {
            let picture = after_tabs(times, mode);
            let file = format!("212-tab-{times}-{name}-{mode_name}.png");
            write_png(&picture, &folder.join(file));
        }
    }
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn tab_from_the_message_box_screen() {
    for (mode, mode_name) in [(ThemeMode::Light, "light"), (ThemeMode::Dark, "dark")] {
        let mut cx = headless_app();
        let takod = sample_takod();
        takod.set_settings_file(appearance_setting(mode));
        let connector = Arc::new(FakeConnector::new(takod.clone(), true));
        let window = open_workspace(connector, &mut cx);
        change_workspace(window, &mut cx, |workspace, _, cx| {
            workspace.select(Screen::session().selection, cx)
        });
        let asked = sample_asked(PNPM_TEST);
        ask_for_permission(Prompted::Asking, asked, &takod, window, &mut cx);
        change_workspace(window, &mut cx, |workspace, window, cx| {
            workspace
                .session_view()
                .update(cx, |view, cx| view.focus_the_composer(window, cx))
        });
        press_tab(1, window.into(), &mut cx);
        let picture = picture_of(&mut cx, window.into());
        let file = format!("212-tab-from-the-message-box-{mode_name}.png");
        write_png(&picture, &output_folder().join(file));
    }
}
