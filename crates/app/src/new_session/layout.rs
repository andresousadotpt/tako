use gpui::{App, Div, Hsla, IntoElement, ParentElement, Styled, div, px};

use crate::labels;
use crate::main_area;
use crate::theme::{TakoTheme, hsla};

pub const WIDTH: f32 = 640.;
const TITLE_GAP: f32 = 40.;

pub fn title_and_composer(subtitle: String, composer: impl IntoElement, cx: &App) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .items_center()
        .justify_center()
        .p_8()
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(TITLE_GAP))
                .w_full()
                .max_w(px(WIDTH))
                .child(main_area::hero(
                    labels::WHAT_ARE_WE_WORKING_ON,
                    subtitle,
                    cx,
                ))
                .child(composer),
        )
}

pub fn composer_border(cx: &App) -> Hsla {
    hsla(cx.palette().border_strong)
}
