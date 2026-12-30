use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, Div, ElementId, InteractiveElement, IntoElement, ParentElement,
    SharedString, Stateful, StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::parts::button::{ButtonKind, button};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

pub const ASK_AN_AGENT: &str = "Ask an agent";

pub type OnAsk = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

pub fn error_line(
    id: impl Into<ElementId>,
    message: impl Into<SharedString>,
    on_ask: OnAsk,
    cx: &App,
) -> Div {
    error_box(
        div().child(message.into()),
        vec![ask_button(id, on_ask, cx)],
        cx,
    )
}

pub fn error_box(text: Div, buttons: Vec<Stateful<Div>>, cx: &App) -> Div {
    let buttons = buttons.into_iter().map(IntoElement::into_any_element);
    error_box_with(text, buttons.collect(), cx)
}

pub fn error_box_with(text: Div, buttons: Vec<AnyElement>, cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .px_3()
        .py(px(10.))
        .rounded(px(6.))
        .border_1()
        .border_color(hsla(palette.error_border))
        .bg(hsla(palette.error_box))
        .child(
            text.min_w_0()
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(palette.error)),
        )
        .child(div().flex().flex_none().gap_3().children(buttons))
}

pub fn error_box_with_buttons_below(text: Div, buttons: Vec<Stateful<Div>>, cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .px_3()
        .py(px(10.))
        .rounded(px(6.))
        .border_1()
        .border_color(hsla(palette.error_border))
        .bg(hsla(palette.error_box))
        .child(
            text.text_role(TextRole::Detail, cx)
                .line_height(px(18.))
                .text_color(hsla(palette.error)),
        )
        .child(div().flex().justify_end().gap_2().children(buttons))
}

pub fn error_box_with_buttons_at_the_left(text: Div, buttons: Vec<Stateful<Div>>, cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .flex()
        .flex_col()
        .gap(px(7.))
        .px_3()
        .pt(px(10.))
        .pb_2()
        .rounded(px(8.))
        .border_1()
        .border_color(hsla(palette.error_border))
        .bg(hsla(palette.error_box))
        .child(
            text.text_role(TextRole::Detail, cx)
                .text_color(hsla(palette.error)),
        )
        .child(div().flex().items_center().gap_2().children(buttons))
}

pub fn ask_button(id: impl Into<ElementId>, on_ask: OnAsk, cx: &App) -> Stateful<Div> {
    button(id, ASK_AN_AGENT, ButtonKind::Primary, cx)
        .debug_selector(|| "ask-an-agent".to_string())
        .on_click(move |event, window, cx| on_ask(event, window, cx))
}
