use gpui::{App, Div, ParentElement, SharedString, Styled, div, px};
use gpui_component::Icon;
use gpui_kit_assets::IconName;
use tako_protocol::language_server::Severity;

use crate::parts::place_list::{CODE_STARTS_AT, LINE_NUMBER_ENDS_AT, row_box};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const MARK: f32 = 12.;
const CROSS: f32 = 9.;
const TRIANGLE: f32 = 14.;
const DOT: f32 = 6.;
const GAP: f32 = 8.;
const FROM_THE_RIGHT: f32 = 10.;

pub struct ProblemLine {
    pub severity: Severity,
    pub number: SharedString,
    pub message: SharedString,
    pub code: Option<SharedString>,
    pub is_picked: bool,
}

pub fn problem_row(line: ProblemLine, cx: &App) -> Div {
    let palette = cx.palette();
    let beside = hsla(if line.is_picked {
        palette.label
    } else {
        palette.muted
    });
    row_box(line.number, line.is_picked, cx, |row| {
        row.child(
            div()
                .flex_none()
                .ml(px(CODE_STARTS_AT - LINE_NUMBER_ENDS_AT))
                .child(mark(line.severity, cx)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .ml(px(GAP))
                .truncate()
                .text_role(TextRole::Detail, cx)
                .child(line.message),
        )
        .children(line.code.map(|code| {
            div()
                .flex_none()
                .ml(px(GAP))
                .text_role(TextRole::MonoSmall, cx)
                .text_color(beside)
                .child(code)
        }))
        .child(div().flex_none().w(px(FROM_THE_RIGHT)))
    })
}

fn mark(severity: Severity, cx: &App) -> Div {
    let palette = cx.palette();
    let place = div().flex().items_center().justify_center().size(px(MARK));
    match severity {
        Severity::Error => place.rounded_full().bg(hsla(palette.error)).child(
            Icon::new(IconName::X)
                .size(px(CROSS))
                .text_color(hsla(palette.background)),
        ),
        Severity::Warning => place.child(
            Icon::new(IconName::TriangleAlert)
                .size(px(TRIANGLE))
                .text_color(hsla(palette.soon)),
        ),
        Severity::Info | Severity::Hint => {
            place.child(div().size(px(DOT)).rounded_full().bg(hsla(palette.muted)))
        }
    }
}
