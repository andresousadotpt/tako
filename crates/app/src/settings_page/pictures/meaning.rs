use gpui::{App, Div, ParentElement, Styled, div, px};
use gpui_component::Icon;
use gpui_kit_assets::IconName;

use crate::settings_page::labels::meaning as labels;
use crate::settings_page::pictures::DRAWING_WIDTH;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const SIDE_WIDTH: f32 = 254.;
const FIELD_HEIGHT: f32 = 30.;
const RESULT_HEIGHT: f32 = 46.;

pub fn draw(cx: &App) -> Div {
    div()
        .flex()
        .justify_between()
        .mt(px(-2.))
        .w(px(DRAWING_WIDTH))
        .child(side(labels::BY_WORDS, nothing_found(cx), cx))
        .child(side(labels::BY_MEANING, one_file(cx), cx))
}

fn side(caption: &'static str, result: Div, cx: &App) -> Div {
    let palette = cx.palette();
    let icon = Icon::new(IconName::Search)
        .size(px(11.))
        .text_color(hsla(palette.muted));
    let field = div()
        .flex()
        .items_center()
        .gap(px(7.))
        .h(px(FIELD_HEIGHT))
        .px(px(11.))
        .rounded(px(6.))
        .border_1()
        .border_color(hsla(palette.border_strong))
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(palette.text))
        .child(icon)
        .child(labels::SAMPLE_SEARCH);
    div()
        .flex()
        .flex_col()
        .gap(px(7.))
        .w(px(SIDE_WIDTH))
        .child(
            div()
                .text_role(TextRole::Small, cx)
                .text_color(hsla(palette.muted))
                .child(caption),
        )
        .child(field)
        .child(result.h(px(RESULT_HEIGHT)).px(px(11.)))
}

fn nothing_found(cx: &App) -> Div {
    div()
        .flex()
        .items_center()
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(cx.palette().muted))
        .child(labels::NOTHING_FOUND)
}

fn one_file(cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .flex()
        .flex_col()
        .justify_center()
        .gap(px(3.))
        .rounded(px(6.))
        .border_1()
        .border_color(hsla(palette.border))
        .text_role(TextRole::Detail, cx)
        .child(
            div()
                .text_role(TextRole::MonoSmall, cx)
                .text_size(px(10.5))
                .text_color(hsla(palette.tako_blue_text))
                .child(labels::SAMPLE_FILE),
        )
        .child(
            div()
                .text_size(px(11.5))
                .text_color(hsla(palette.text_soft))
                .child(labels::SAMPLE_LINE),
        )
}
