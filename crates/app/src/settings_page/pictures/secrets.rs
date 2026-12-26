use gpui::{App, Div, ParentElement, Styled, div, px};

use crate::settings_page::labels::privacy as labels;
use crate::settings_page::pictures::DRAWING_WIDTH;
use crate::settings_page::pictures::arrow::arrow;
use crate::theme::palette::Color;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const NAME: &str = "password=";
const SAMPLE: &str = "k7Qz2mVx9RtL";
const REMOVED: &str = "[REDACTED]";

pub fn draw(cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .flex()
        .items_end()
        .justify_between()
        .mt(px(-2.))
        .w(px(DRAWING_WIDTH))
        .child(side(labels::THE_ERROR, SAMPLE, palette.error, cx))
        .child(arrow(28., cx).mb(px(9.)))
        .child(side(
            labels::WHAT_THE_AGENT_GETS,
            REMOVED,
            palette.success,
            cx,
        ))
}

fn side(caption: &'static str, value: &'static str, color: Color, cx: &App) -> Div {
    let palette = cx.palette();
    let text = div()
        .flex()
        .items_center()
        .h(px(30.))
        .px(px(9.))
        .rounded(px(6.))
        .border_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.subtle))
        .text_role(TextRole::MonoSmall, cx)
        .text_color(hsla(palette.text_soft))
        .child(NAME)
        .child(div().text_color(hsla(color)).child(value));
    div()
        .flex()
        .flex_col()
        .gap(px(5.))
        .w(px(240.))
        .child(
            div()
                .text_role(TextRole::Small, cx)
                .text_color(hsla(palette.muted))
                .child(caption),
        )
        .child(text)
}

#[cfg(test)]
mod tests {
    use tako_redact::redact;

    use super::*;

    #[test]
    fn the_picture_shows_what_redaction_really_does() {
        let sent = redact(&format!("{NAME}{SAMPLE}"), &[] as &[&str]);
        assert_eq!(sent, format!("{NAME}{REMOVED}"));
    }
}
