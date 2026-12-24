use gpui::{
    App, Div, InteractiveElement, ParentElement, SharedString, Stateful,
    StatefulInteractiveElement, Styled, div, px,
};
use tako_protocol::language_server::Severity;

use crate::parts::raised::raised;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const TALLEST_MESSAGE: f32 = 240.;

pub fn problem_card(
    severity: Severity,
    message: SharedString,
    code: Option<SharedString>,
    actions: [Stateful<Div>; 2],
    cx: &App,
) -> Div {
    let palette = cx.palette();
    let card = raised(6., cx).flex_col().gap(px(10.)).p(px(11.));
    let (card, color) = match severity {
        Severity::Error => (
            card.bg(hsla(palette.error_box))
                .border_color(hsla(palette.error_border)),
            palette.error,
        ),
        Severity::Warning | Severity::Info | Severity::Hint => (card, palette.text),
    };
    card.child(
        div()
            .id("problem-message")
            .max_h(px(TALLEST_MESSAGE))
            .overflow_y_scroll()
            .text_role(TextRole::Detail, cx)
            .text_color(hsla(color))
            .child(message),
    )
    .child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_4()
            .child(div().flex().flex_none().gap_4().children(actions))
            .children(code.map(|code| {
                div()
                    .min_w_0()
                    .truncate()
                    .text_role(TextRole::MonoSmall, cx)
                    .text_color(hsla(palette.muted))
                    .child(code)
            })),
    )
}
