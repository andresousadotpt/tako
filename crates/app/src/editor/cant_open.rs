use gpui::{
    App, Div, InteractiveElement, ParentElement, StatefulInteractiveElement, Styled, div, px,
};

use crate::editor::another_app;
use crate::editor::file_store::{CantOpen, WhyNot};
use crate::editor::labels;
use crate::parts::button::{ButtonKind, button};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

pub fn cant_open(file: &CantOpen, cx: &App) -> Div {
    let palette = cx.palette();
    let is_a_file = matches!(
        file.reason,
        WhyNot::Binary | WhyNot::OtherEncoding | WhyNot::TooBig
    );
    let path = file.path.clone();
    let another_app = is_a_file.then(|| {
        div().flex().pt(px(10.)).child(
            button(
                "open-in-another-app",
                labels::OPEN_IN_ANOTHER_APP,
                ButtonKind::Secondary,
                cx,
            )
            .debug_selector(|| "open-in-another-app".to_string())
            .on_click(move |_, _, cx| another_app::open(&path, cx)),
        )
    });
    div()
        .debug_selector(|| "cant-open".to_string())
        .flex()
        .flex_col()
        .flex_1()
        .gap(px(9.))
        .px_6()
        .pt(px(46.))
        .bg(hsla(palette.background))
        .child(
            div()
                .text_role(TextRole::Label, cx)
                .text_size(px(16.))
                .line_height(px(19.))
                .text_color(hsla(palette.text))
                .child(labels::CANT_EDIT),
        )
        .child(
            div()
                .text_role(TextRole::Body, cx)
                .text_color(hsla(palette.muted))
                .child(labels::why_not(&file.reason)),
        )
        .children(another_app)
}
