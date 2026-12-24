use gpui::{AnyElement, App, Div, ParentElement, Pixels, SharedString, Styled, div, px};

use crate::parts::raised::raised;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const AROUND: f32 = 6.;
const BORDER: f32 = 1.;
const FIELD_PADDING: f32 = 6.;
const FIELD: Pixels = px(28.);
const NARROWEST: Pixels = px(229.);
const WIDEST: Pixels = px(345.);
const UNDER_THE_FIELD: Pixels = px(6.);

pub const NAME_STARTS_AT: Pixels = px(AROUND + 2. * BORDER + FIELD_PADDING);
pub const FIELD_STARTS_AT: Pixels = px(AROUND + BORDER);
pub const FIELD_HEIGHT: Pixels = FIELD;

pub enum UnderTheField {
    Keys([&'static str; 2]),
    Working(&'static str),
    Error(SharedString),
}

pub fn rename_field(input: AnyElement, under: UnderTheField, cx: &App) -> Div {
    let palette = cx.palette();
    let border = match under {
        UnderTheField::Error(_) => palette.error_border,
        UnderTheField::Keys(_) | UnderTheField::Working(_) => palette.active,
    };
    raised(10., cx)
        .flex_col()
        .min_w(NARROWEST)
        .max_w(WIDEST)
        .p(px(AROUND))
        .gap(UNDER_THE_FIELD)
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .w_full()
                .h(FIELD)
                .px(px(FIELD_PADDING))
                .rounded(px(6.))
                .border_1()
                .border_color(hsla(border))
                .bg(hsla(palette.background))
                .text_role(TextRole::Mono, cx)
                .text_color(hsla(palette.text))
                .child(input),
        )
        .child(under_the_field(under, cx))
}

fn under_the_field(under: UnderTheField, cx: &App) -> Div {
    let palette = cx.palette();
    let row = div()
        .flex()
        .px(px(BORDER + FIELD_PADDING))
        .pb(px(4.))
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(palette.muted));
    match under {
        UnderTheField::Keys(keys) => row.gap(px(14.)).children(keys),
        UnderTheField::Working(says) => row.child(says),
        UnderTheField::Error(why) => {
            let lines = why.lines().map(|line| div().child(line.to_string()));
            row.flex_col()
                .text_color(hsla(palette.error))
                .children(lines)
        }
    }
}
