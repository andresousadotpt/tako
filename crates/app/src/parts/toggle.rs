use gpui::{App, ElementId};
use gpui_component::switch::Switch;

use crate::theme::{TakoTheme, hsla};

pub fn toggle(id: impl Into<ElementId>, on: bool, cx: &App) -> Switch {
    Switch::new(id)
        .checked(on)
        .color(hsla(cx.palette().tako_blue))
}
