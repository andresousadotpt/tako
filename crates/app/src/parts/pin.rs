use gpui::{
    App, Div, InteractiveElement, ParentElement, Pixels, SharedString, Stateful,
    StatefulInteractiveElement, Styled, Window, div, px, rems,
};

use crate::labels;
use crate::parts::hover_text::hover_text;
use crate::pins::PinMark;
use crate::story_files::LineKind;
use crate::text_width::text_width;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const DOT: f32 = 14.;
const STAR: f32 = 10.;
const BETWEEN_THE_SIGN_AND_THE_NAME: f32 = 5.;
const BEFORE_THE_SIGN: f32 = 6.;
const AFTER_THE_NAME: f32 = 8.;
const BORDERS: f32 = 2.;
const HEIGHT: f32 = 21.;
const PLACE_AT_THE_RIGHT: f32 = 106.;
const RIGHT_EDGE: f32 = 4.;
const LIBRARY_PADDING_REMS: f32 = 0.75;
const LIBRARY_BORDER: f32 = 1.;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PinText {
    Name,
    NameAndLineGone,
    NameWithLineGoneOnHover,
}

pub fn pin(id: SharedString, mark: PinMark, text: PinText, cx: &App) -> Stateful<Div> {
    let palette = cx.palette();
    let blue = hsla(palette.tako_blue);
    let selector = id.to_string();
    let shape = div()
        .id(id)
        .debug_selector(move || selector)
        .flex()
        .flex_none()
        .items_center()
        .h(px(HEIGHT))
        .pl(px(BEFORE_THE_SIGN))
        .pr(px(AFTER_THE_NAME))
        .rounded_full()
        .border_1()
        .text_role(TextRole::Section, cx)
        .text_color(hsla(palette.tako_blue_text));
    let (shape, sign) = match mark {
        PinMark::RightGuess | PinMark::WrongGuess => (
            shape
                .bg(hsla(palette.ice_strong))
                .border_color(hsla(palette.ice_strong)),
            div().size(px(DOT)).rounded_full().bg(blue),
        ),
        PinMark::Surprise => (
            shape
                .bg(hsla(palette.background))
                .border_dashed()
                .border_color(blue),
            div().w(px(STAR)).child("✦"),
        ),
    };
    let shape = shape
        .child(sign.flex_none().mr(px(BETWEEN_THE_SIGN_AND_THE_NAME)))
        .child(labels::compare::pin(mark));
    match text {
        PinText::Name => shape,
        PinText::NameAndLineGone => shape.child(
            div()
                .text_role(TextRole::Small, cx)
                .child(labels::compare::LINE_GONE),
        ),
        PinText::NameWithLineGoneOnHover => {
            shape.tooltip(hover_text(labels::compare::LINE_GONE_MEANS))
        }
    }
}

pub fn width_with_line_gone(mark: PinMark, window: &Window, cx: &App) -> f32 {
    let sign = match mark {
        PinMark::RightGuess | PinMark::WrongGuess => DOT,
        PinMark::Surprise => STAR,
    };
    let name = text_width(labels::compare::pin(mark), TextRole::Section, window, cx);
    let line_gone = text_width(labels::compare::LINE_GONE, TextRole::Small, window, cx);
    let around = BEFORE_THE_SIGN + BETWEEN_THE_SIGN_AND_THE_NAME + AFTER_THE_NAME + BORDERS;
    sign + name + line_gone + around
}

pub fn pin_row(
    pins: impl IntoIterator<Item = Stateful<Div>>,
    under: LineKind,
    width: Pixels,
    window: &Window,
    cx: &App,
) -> Div {
    let palette = cx.palette();
    let fill = match under {
        LineKind::Removed => palette.error_box,
        LineKind::Added => palette.success_box,
        LineKind::Unchanged => palette.background,
    };
    let padding = rems(LIBRARY_PADDING_REMS).to_pixels(window.rem_size());
    let above = padding + px(LIBRARY_BORDER);
    div().relative().h_0().child(
        div()
            .absolute()
            .top(-above)
            .left(-padding)
            .flex()
            .items_center()
            .justify_end()
            .w(width)
            .h(above * 2.)
            .pr(px(RIGHT_EDGE))
            .bg(hsla(fill))
            .block_mouse_except_scroll()
            .child(
                div()
                    .flex()
                    .gap_2()
                    .min_w(px(PLACE_AT_THE_RIGHT))
                    .children(pins),
            ),
    )
}
