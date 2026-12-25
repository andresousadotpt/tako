use gpui::{
    App, Div, InteractiveElement, ParentElement, SharedString, Stateful,
    StatefulInteractiveElement, Styled, div, px,
};

use crate::parts::dialog::title_line;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const LONGEST_OUTPUT: f32 = 256.;

pub fn red_title(title: impl Into<SharedString>, cx: &App) -> Div {
    let error = hsla(cx.palette().error);
    div()
        .flex()
        .items_center()
        .gap_2()
        .child(div().flex_none().size_2().rounded_full().bg(error))
        .child(
            title_line(cx)
                .min_w_0()
                .text_color(error)
                .child(title.into()),
        )
}

pub fn output_box(
    id: &'static str,
    command: Option<&str>,
    output: &str,
    cx: &App,
) -> Stateful<Div> {
    let palette = cx.palette();
    div()
        .id(id)
        .debug_selector(move || id.to_string())
        .flex()
        .flex_col()
        .gap_1()
        .max_h(px(LONGEST_OUTPUT))
        .overflow_y_scroll()
        .px(px(10.))
        .py_2()
        .rounded(px(6.))
        .border_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.sidebar))
        .children(command.map(|command| {
            div()
                .text_role(TextRole::MonoSmall, cx)
                .line_height(px(15.))
                .text_color(hsla(palette.label))
                .child(command.to_string())
        }))
        .child(
            div()
                .text_role(TextRole::Mono, cx)
                .text_color(hsla(palette.text))
                .child(output.to_string()),
        )
}
