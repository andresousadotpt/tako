use gpui::prelude::FluentBuilder;
use gpui::{
    App, Div, InteractiveElement, ParentElement, StatefulInteractiveElement, Styled, div, px,
};
use tako_protocol::task::Confidence;

use crate::labels::guess::sure;
use crate::parts::button::NamedButton;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const LEVELS: [(Confidence, &str); 3] = [
    (Confidence::Guessing, "sure-guessing"),
    (Confidence::FairlySure, "sure-fairly"),
    (Confidence::Certain, "sure-certain"),
];

pub fn levels(
    can_send: bool,
    say: impl Fn(Confidence, &mut App) + Clone + 'static,
    cx: &App,
) -> Div {
    let palette = cx.palette();
    let color = if can_send {
        palette.text_soft
    } else {
        palette.muted
    };
    let level = |(confidence, id): (Confidence, &'static str)| {
        let say = say.clone();
        div()
            .id(id)
            .button_named(sure(confidence))
            .debug_selector(move || id.to_string())
            .px(px(12.))
            .py(px(3.))
            .rounded(px(5.))
            .text_role(TextRole::Detail, cx)
            .text_color(hsla(color))
            .when(can_send, |level| {
                level
                    .tab_index(0)
                    .cursor_pointer()
                    .hover(|style| style.bg(hsla(palette.fill)))
                    .focus_visible(|style| style.bg(hsla(palette.fill)))
                    .on_click(move |_, _, cx| {
                        cx.stop_propagation();
                        say(confidence, cx);
                    })
            })
            .child(sure(confidence))
    };
    div()
        .flex()
        .flex_none()
        .rounded(px(6.))
        .border_1()
        .border_color(hsla(palette.border_strong))
        .bg(hsla(palette.background))
        .children(LEVELS.map(level))
}
