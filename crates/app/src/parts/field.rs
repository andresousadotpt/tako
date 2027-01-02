use gpui::{
    App, Div, Entity, Focusable, InteractiveElement, IntoElement, ParentElement, Styled, Window,
    div, px,
};
use gpui_component::input::{Input, InputState, Textarea, TextareaState};

use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

pub const FIELD_HEIGHT: f32 = 32.;

pub fn labeled(label: &'static str, content: impl IntoElement, cx: &App) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(
            div()
                .text_role(TextRole::Button, cx)
                .text_color(hsla(cx.palette().muted))
                .child(label),
        )
        .child(content)
}

pub fn one_line(
    id: &'static str,
    input: &Entity<InputState>,
    role: TextRole,
    window: &Window,
    cx: &App,
) -> Div {
    let has_focus = input.focus_handle(cx).is_focused(window);
    text_box(id, has_focus, cx)
        .h(px(FIELD_HEIGHT))
        .child(Input::new(input).appearance(false).text_role(role, cx))
}

pub fn several_lines(
    id: &'static str,
    input: &Entity<TextareaState>,
    window: &Window,
    cx: &App,
) -> Div {
    let has_focus = input.focus_handle(cx).is_focused(window);
    let input = Textarea::new(input)
        .appearance(false)
        .text_role(TextRole::Body, cx);
    text_box(id, has_focus, cx).child(div().flex_1().min_w_0().child(input))
}

fn text_box(id: &'static str, has_focus: bool, cx: &App) -> Div {
    let palette = cx.palette();
    let border = if has_focus {
        palette.active
    } else {
        palette.border_strong
    };
    div()
        .debug_selector(move || id.to_string())
        .flex()
        .items_center()
        .min_w_0()
        .rounded(px(6.))
        .border_1()
        .border_color(hsla(border))
        .bg(hsla(palette.background))
        .text_color(hsla(palette.text))
        .text_role(TextRole::Body, cx)
}
