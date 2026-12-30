use gpui::{
    App, AppContext, Bounds, Context, Entity, InteractiveElement, IntoElement, ParentElement,
    Pixels, Render, Size, Styled, Subscription, Window, WindowBackgroundAppearance, WindowBounds,
    WindowKind, WindowOptions, div, point, px, size,
};
use gpui_component::ActiveTheme;

use crate::actions::CloseWindow;
use crate::connection::Connection;
use crate::palette::view::{OnScreen, OnlyGroup, PaletteView, Place, TOP, WIDTH, tallest_card};
use crate::{shell, shortcut};

pub const ABOVE: Pixels = px(110.);
const BESIDE: Pixels = px(150.);
const BELOW: Pixels = px(180.);

pub struct PalettePanel {
    view: Entity<PaletteView>,
    _subscriptions: [Subscription; 2],
}

impl PalettePanel {
    pub fn new(
        connection: Entity<Connection>,
        on_screen: Option<OnScreen>,
        window: &mut Window,
        cx: &mut Context<PalettePanel>,
    ) -> PalettePanel {
        shortcut::remove_the_macos_shadow(window, cx);
        let view = cx.new(|cx| PaletteView::new(connection, on_screen, Place::Panel, window, cx));
        let picked = cx.subscribe(&view, |_, _, event, cx| {
            shell::run_from_the_panel(event.clone(), cx)
        });
        let left = cx.observe_window_activation(window, |panel, window, cx| {
            if !window.is_window_active() && !panel.view.read(cx).is_starting_something() {
                shell::close_the_panel(cx);
            }
        });
        window.activate_window();
        PalettePanel {
            view,
            _subscriptions: [picked, left],
        }
    }

    pub fn show_only(&self, group: OnlyGroup, window: &mut Window, cx: &mut Context<PalettePanel>) {
        self.view
            .update(cx, |palette, cx| palette.show_only(group, window, cx));
    }

    #[cfg(test)]
    pub fn view(&self) -> &Entity<PaletteView> {
        &self.view
    }
}

impl Render for PalettePanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<PalettePanel>) -> impl IntoElement {
        div()
            .id("palette-panel")
            .debug_selector(|| "palette-panel".to_string())
            .on_action(|_: &CloseWindow, _, cx| shell::close_the_panel(cx))
            .on_any_mouse_down(|_, _, cx| shell::close_the_panel(cx))
            .flex()
            .size_full()
            .justify_center()
            .items_start()
            .pt(ABOVE)
            .text_color(cx.theme().foreground)
            .child(
                div()
                    .on_any_mouse_down(|_, _, cx| cx.stop_propagation())
                    .child(self.view.clone()),
            )
    }
}

pub fn window_options(cx: &App) -> WindowOptions {
    let display = shortcut::screen_you_type_in(cx)
        .and_then(|screen| cx.find_display(screen))
        .or_else(|| cx.primary_display());
    let bounds = display
        .as_ref()
        .map(|display| bounds_on(display.bounds().size));
    WindowOptions {
        window_bounds: bounds.map(WindowBounds::Windowed),
        display_id: display.map(|display| display.id()),
        titlebar: None,
        show: false,
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        window_background: WindowBackgroundAppearance::Transparent,
        ..WindowOptions::default()
    }
}

pub fn bounds_on(screen: Size<Pixels>) -> Bounds<Pixels> {
    let width = BESIDE + WIDTH + BESIDE;
    let top = TOP - ABOVE;
    let height = (ABOVE + tallest_card() + BELOW).min(screen.height - top);
    Bounds {
        origin: point((screen.width - width) / 2., top),
        size: size(width, height),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_card_sits_where_the_overlay_draws_it() {
        let panel = bounds_on(size(px(1440.), px(900.)));
        assert_eq!(panel.origin.x + BESIDE, px(420.));
        assert_eq!(panel.origin.y + ABOVE, TOP);
        assert_eq!(panel.size.width, px(900.));
    }

    #[test]
    fn a_short_screen_makes_the_panel_shorter() {
        let panel = bounds_on(size(px(1024.), px(600.)));
        assert_eq!(panel.bottom(), px(600.));
    }
}
