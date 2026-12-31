use gpui::{App, Div, ParentElement, Styled, div, px};

use crate::settings_page::pictures::place::{Place, at, line};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const LEFT: f32 = 12.;
const THICKNESS: f32 = 5.;
const TINY: f32 = 9.5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Round {
    Never,
    Offered,
}

pub fn draw(round: Round, cx: &App) -> Div {
    let palette = cx.palette();
    let said = |top: f32, width: f32| line(LEFT, top, width, THICKNESS, palette.border);
    let thread = div()
        .bg(hsla(palette.background))
        .child(said(12., 60.))
        .child(said(22., 92.));
    match round {
        Round::Never => thread.child(said(32., 74.)),
        Round::Offered => thread.child(offer(cx)),
    }
}

fn offer(cx: &App) -> Div {
    let palette = cx.palette();
    let card = Place {
        left: 10.,
        top: 36.,
        width: 148.,
        height: 28.,
    };
    let start = div()
        .px(px(5.))
        .py(px(2.))
        .rounded(px(3.))
        .bg(hsla(palette.primary))
        .text_color(hsla(palette.primary_text))
        .child("Start");
    at(card)
        .flex()
        .items_center()
        .gap(px(5.))
        .px(px(6.))
        .rounded(px(6.))
        .border_1()
        .border_color(hsla(palette.ice_strong))
        .bg(hsla(palette.ice))
        .text_role(TextRole::Section, cx)
        .text_size(px(TINY))
        .text_color(hsla(palette.text))
        .child(div().text_color(hsla(palette.tako_blue_text)).child("✦"))
        .child(div().flex_1().child("3 quick items"))
        .child(start)
}
