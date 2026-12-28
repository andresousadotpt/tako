use gpui::{
    App, ClickEvent, Div, InteractiveElement, ParentElement, StatefulInteractiveElement, Styled,
    Window, div, px,
};

use crate::labels::guess as labels;
use crate::parts::button::{ButtonKind, button};
use crate::parts::covered::covered_code;
use crate::parts::raised::raised;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const WIDTH: f32 = 300.;
const CORNERS: f32 = 10.;

pub fn cover(
    files: u32,
    on_peek: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Div {
    let palette = cx.palette();
    let peek = button(
        "peek-anyway",
        labels::PEEK_ANYWAY,
        ButtonKind::Secondary,
        cx,
    )
    .debug_selector(|| "peek-anyway".to_string())
    .child(div().ml(px(10.)).text_color(hsla(palette.muted)).child("P"))
    .on_click(on_peek);
    let note = raised(CORNERS, cx)
        .debug_selector(|| "hidden-until-you-guess".to_string())
        .flex()
        .flex_col()
        .items_center()
        .w(px(WIDTH))
        .px(px(16.))
        .pt(px(16.))
        .pb(px(12.))
        .child(
            div()
                .text_role(TextRole::Label, cx)
                .text_color(hsla(palette.text))
                .child(labels::HIDDEN),
        )
        .child(
            div()
                .mt(px(6.))
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(palette.muted))
                .child(labels::files_changed(files)),
        )
        .child(peek.mt(px(10.)))
        .child(
            div()
                .mt(px(8.))
                .text_role(TextRole::Small, cx)
                .text_color(hsla(palette.label))
                .child(labels::PEEKING_SKIPS_IT),
        );
    div()
        .relative()
        .flex_1()
        .min_h_0()
        .overflow_hidden()
        .child(covered_code(cx))
        .child(
            div()
                .absolute()
                .top(px(64.))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(note),
        )
}
