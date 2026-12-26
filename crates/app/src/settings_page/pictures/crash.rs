use gpui::{App, Div, ParentElement, Styled, div, px};
use tako_crash::CrashReports;

use crate::settings_page::pictures::arrow::{arrow, edge_of_your_mac};
use crate::settings_page::pictures::place::{Place, at, line};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const GITHUB: &str = "GitHub";
const STAYS_HERE: &str = "stays here";

pub fn draw(setting: CrashReports, cx: &App) -> Div {
    let palette = cx.palette();
    let card = div()
        .bg(hsla(palette.background))
        .text_color(hsla(palette.text))
        .child(report(cx));
    match setting {
        CrashReports::Ask => sent(card, 87., 20., cx).child(question(cx)),
        CrashReports::Always => sent(card, 57., 50., cx),
        CrashReports::Never => card
            .child(
                word(55.)
                    .text_role(TextRole::Small, cx)
                    .text_color(hsla(palette.muted))
                    .child(STAYS_HERE),
            )
            .child(edge_of_your_mac(cx).left(px(127.)).top(px(5.)).h(px(60.))),
    }
}

fn sent(card: Div, arrow_from: f32, arrow_length: f32, cx: &App) -> Div {
    let edge = || edge_of_your_mac(cx).left(px(99.)).h(px(24.));
    card.child(edge().top(px(5.)))
        .child(edge().top(px(45.)))
        .child(
            arrow(arrow_length, cx)
                .absolute()
                .left(px(arrow_from))
                .top(px(29.)),
        )
        .child(word(116.).text_role(TextRole::Section, cx).child(GITHUB))
}

fn word(left: f32) -> Div {
    div()
        .absolute()
        .left(px(left))
        .top_0()
        .h_full()
        .flex()
        .items_center()
}

fn report(cx: &App) -> Div {
    let palette = cx.palette();
    let lines = [22., 16., 20., 12.].into_iter().enumerate();
    let paper = Place {
        left: 13.,
        top: 14.,
        width: 34.,
        height: 42.,
    };
    at(paper)
        .rounded(px(4.))
        .border_1()
        .border_color(hsla(palette.border_strong))
        .bg(hsla(palette.background))
        .children(
            lines.map(|(row, width)| {
                line(5., 7. + 6. * row as f32, width, 2.5, palette.border_strong)
            }),
        )
}

fn question(cx: &App) -> Div {
    let palette = cx.palette();
    let circle = Place {
        left: 61.,
        top: 25.,
        width: 20.,
        height: 20.,
    };
    at(circle)
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(hsla(palette.primary))
        .text_role(TextRole::Button, cx)
        .text_color(hsla(palette.primary_text))
        .child("?")
}
