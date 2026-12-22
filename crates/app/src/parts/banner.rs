use gpui::{App, Div, ParentElement, SharedString, Stateful, Styled, div, px};

use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const HEIGHT: f32 = 48.;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Error,
    Question,
}

pub struct Banner {
    pub tone: Tone,
    pub title: SharedString,
    pub detail: SharedString,
    pub ask_error: Option<SharedString>,
}

pub fn banner(banner: Banner, buttons: Vec<Stateful<Div>>, cx: &App) -> Div {
    let palette = cx.palette();
    let (fill, line, title) = match banner.tone {
        Tone::Error => (palette.error_box, palette.error_border, palette.error),
        Tone::Question => (palette.soon_badge, palette.border, palette.text),
    };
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
        .border_color(hsla(line))
        .bg(hsla(fill))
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
                        .text_color(hsla(title))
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
