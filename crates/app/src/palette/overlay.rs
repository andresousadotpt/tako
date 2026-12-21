use gpui::{Context, Entity, InteractiveElement, IntoElement, ParentElement, Styled, div};

use crate::palette::view::{PaletteView, TOP};
use crate::theme::{TakoTheme, hsla};
use crate::workspace::Workspace;

pub fn render(view: Entity<PaletteView>, cx: &Context<Workspace>) -> impl IntoElement {
    let palette = cx.palette();
    div()
        .id("palette-overlay")
        .debug_selector(|| "palette-overlay".to_string())
        .absolute()
        .inset_0()
        .occlude()
        .flex()
        .justify_center()
        .items_start()
        .pt(TOP)
        .bg(hsla(palette.dim).opacity(palette.dim_alpha))
        .on_any_mouse_down(
            cx.listener(|workspace, _, window, cx| workspace.close_palette(window, cx)),
        )
        .child(
            div()
                .on_any_mouse_down(|_, _, cx| cx.stop_propagation())
                .child(view),
        )
}
