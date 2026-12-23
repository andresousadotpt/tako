use gpui::{App, IntoElement, px};
use gpui_component::spinner::Spinner;
use gpui_component::{IconName, Sizable};

use crate::theme::{TakoTheme, hsla};

const SIZE: f32 = 14.;

pub fn working(cx: &App) -> impl IntoElement {
    Spinner::new()
        .icon(IconName::LoaderCircle)
        .color(hsla(cx.palette().tako_blue))
        .with_size(px(SIZE))
}
