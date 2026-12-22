use gpui::{App, Div, ParentElement, SharedString, Stateful, Styled, div, px};

use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const HEIGHT: f32 = 48.;

pub struct Banner {
    pub title: SharedString,
    pub detail: SharedString,
    pub ask_error: Option<SharedString>,
}

pub fn error_banner(banner: Banner, buttons: Vec<Stateful<Div>>, cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap_3()
        .min_h(px(HEIGHT))
        .py(px(7.))
        .pl(px(14.))
        .pr_3()
        .border_b_1()
        .border_color(hsla(palette.error_border))
        .bg(hsla(palette.error_box))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(px(2.))
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(palette.text_soft))
                .child(
                    div()
                        .text_role(TextRole::Label, cx)
                        .text_color(hsla(palette.error))
                        .child(banner.title),
                )
                .child(banner.detail)
                .children(
                    banner
                        .ask_error
                        .map(|error| div().text_color(hsla(palette.error)).child(error)),
                ),
        )
        .child(div().flex().flex_none().gap_2().children(buttons))
}
