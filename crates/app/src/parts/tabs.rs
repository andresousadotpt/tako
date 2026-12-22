use gpui::prelude::FluentBuilder;
use gpui::{App, Div, InteractiveElement, ParentElement, SharedString, Stateful, Styled, div, px};

use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const HEIGHT: f32 = 40.;

pub fn tab_bar(cx: &App) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap_1()
        .h(px(HEIGHT))
        .px_3()
        .border_b_1()
        .border_color(hsla(cx.palette().border))
}

pub fn tab(
    id: &'static str,
    name: &'static str,
    counts: Option<SharedString>,
    selected: bool,
    cx: &App,
) -> Stateful<Div> {
    let palette = cx.palette();
    let fill = hsla(palette.fill);
    let hover = hsla(palette.text_soft);
    let (role, color) = if selected {
        (TextRole::Button, palette.text)
    } else {
        (TextRole::Detail, palette.muted)
    };
    div()
        .id(id)
        .debug_selector(move || id.to_string())
        .flex()
        .flex_none()
        .items_center()
        .gap_1p5()
        .px(px(10.))
        .py(px(5.))
        .rounded(px(6.))
        .text_role(role, cx)
        .text_color(hsla(color))
        .cursor_pointer()
        .map(|tab| match selected {
            true => tab.bg(fill),
            false => tab.hover(move |style| style.bg(fill).text_color(hover)),
        })
        .child(name)
        .children(counts.map(|counts| {
            div()
                .text_role(TextRole::MonoSmall, cx)
                .text_color(hsla(palette.label))
                .child(counts)
        }))
}
