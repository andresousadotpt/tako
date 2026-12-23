use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AppContext, Context, Entity, IntoElement, ParentElement, Render, Styled, Window, div, px, size,
};
use gpui_component::ThemeMode;

use super::{
    PaletteState, Picture, SAMPLE_SESSION, SCREEN_HEIGHT, SCREEN_WIDTH, Screen, appearance_setting,
    headless_app, output_folder, picture_of, preview_screen, render_both, sample_takod,
    write_pictures,
};
use crate::connector::Connector;
use crate::fake_connector::FakeConnector;
use crate::palette::panel::{self, PalettePanel};
use crate::shell;
use crate::shortcut;
use crate::shortcut::fake::FakeHost;
use crate::shortcut::host::Refusal;
use crate::theme::{TakoTheme, hsla};
use crate::workspace::{Selection, Workspace};
use tako_protocol::types::SessionId;

pub(super) struct AnotherApp {
    pub(super) panel: Entity<PalettePanel>,
}

impl Render for AnotherApp {
    fn render(&mut self, _: &mut Window, cx: &mut Context<AnotherApp>) -> impl IntoElement {
        let bounds = panel::bounds_on(size(px(SCREEN_WIDTH), px(SCREEN_HEIGHT)));
        div()
            .relative()
            .size_full()
            .bg(hsla(cx.palette().background))
            .child(
                div()
                    .absolute()
                    .left(bounds.origin.x)
                    .top(bounds.origin.y)
                    .w(bounds.size.width)
                    .h(bounds.size.height)
                    .child(self.panel.clone()),
            )
    }
}

fn render_over_another_app(mode: ThemeMode) -> Picture {
    let mut cx = headless_app();
    let takod = sample_takod();
    takod.set_settings_file(appearance_setting(mode));
    let connector: Arc<dyn Connector> = Arc::new(FakeConnector::new(takod, true));
    cx.update(|cx| {
        shortcut::start(
            Rc::new(FakeHost::default()),
            "/Users/example/.tako".into(),
            cx,
        );
        shell::set_up(connector, Rc::new(|_| {}), cx);
    });
    cx.run_until_parked();
    let screen = size(px(SCREEN_WIDTH), px(SCREEN_HEIGHT));
    let window = cx
        .open_window(screen, |window, cx| {
            let connection = shell::connection(cx);
            cx.new(|cx| Workspace::new(connection, window, cx))
        })
        .expect("can't open the headless window");
    let session = Selection::Session(SessionId(SAMPLE_SESSION.to_string()));
    let on_screen = cx
        .update(|cx| {
            window.update(cx, |workspace, _, cx| {
                workspace.select(session, cx);
                workspace.on_screen()
            })
        })
        .expect("can't select in the window");
    cx.run_until_parked();
    let over = cx
        .open_window(screen, |window, cx| {
            let connection = shell::connection(cx);
            let panel = cx.new(|cx| PalettePanel::new(connection, Some(on_screen), window, cx));
            cx.new(|_| AnotherApp { panel })
        })
        .expect("can't open the headless panel");
    cx.run_until_parked();
    picture_of(&mut cx, over.into())
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn palette_over_another_app_screen() {
    write_pictures(
        "48-palette-over-app",
        "scale/48-palette-over-app.png",
        &render_over_another_app(ThemeMode::Light),
        &render_over_another_app(ThemeMode::Dark),
        &output_folder(),
    );
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn palette_shortcut_taken_screens() {
    let refused = |refusal| Screen {
        palette: Some(""),
        palette_state: PaletteState::ShortcutRefused(refusal),
        ..Screen::session()
    };
    preview_screen(
        "49-palette-shortcut-taken",
        "scale/49-palette-shortcut-taken.png",
        refused(Refusal::AnotherAppHasIt),
    );
    render_both("49-palette-macos-refused", refused(Refusal::MacOs));
}
