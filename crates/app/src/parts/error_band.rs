use gpui::{App, Div, ParentElement, SharedString, Stateful, Styled, div, px};

use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const HEIGHT: f32 = 58.;
pub const PATH_INDENT: f32 = 40.;
pub const TAB_INDENT: f32 = 17.;

pub struct ErrorBand {
    pub title: &'static str,
    pub text: SharedString,
    pub text_role: TextRole,
    pub output: Option<SharedString>,
    pub indent: f32,
    pub ask_error: Option<SharedString>,
}

pub fn error_band(band: ErrorBand, buttons: Vec<Stateful<Div>>, cx: &App) -> Div {
    let palette = cx.palette();
    let (padding, gap) = match band.output {
        Some(_) => (12., 4.),
        None => (10., 3.),
    };
    div()
        .flex()
        .items_center()
        .gap_3()
        .min_h(px(HEIGHT))
        .py(px(padding))
        .pl(px(band.indent))
        .pr_4()
        .bg(hsla(palette.error_box))
        .text_color(hsla(palette.error))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(px(gap))
                .child(div().text_role(TextRole::Button, cx).child(band.title))
                .child(div().text_role(band.text_role, cx).child(band.text))
                .children(band.output.map(|output| {
                    div()
                        .text_role(TextRole::MonoSmall, cx)
                        .truncate()
                        .child(output)
                }))
                .children(
                    band.ask_error
                        .map(|error| div().text_role(TextRole::Detail, cx).child(error)),
                ),
        )
        .child(div().flex().flex_none().gap_2().children(buttons))
}
