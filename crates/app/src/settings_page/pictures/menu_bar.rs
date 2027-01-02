use gpui::{App, Div, ParentElement, Styled, div, px};

use crate::settings_page::pictures::place::{Place, at, line};
use crate::theme::palette::Color;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const PICKED: Color = Color(0x2F6FEB);
const ON_PICKED: Color = Color(0xFFFFFF);
const BAR_HEIGHT: f32 = 11.;
const MENU_WIDTH: f32 = 128.;
const INSIDE: f32 = MENU_WIDTH - 16.;
const TINY: f32 = 9.5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuPicture {
    WithoutPractice,
    WithPractice,
}

pub fn draw(menu: MenuPicture, cx: &App) -> Div {
    div()
        .overflow_hidden()
        .bg(hsla(cx.palette().background))
        .child(bar(cx))
        .child(open_menu(menu, cx))
}

fn bar(cx: &App) -> Div {
    let palette = cx.palette();
    let logo = line(103., 2., 7., 7., palette.tako_blue).rounded(px(2.));
    let dots = [113., 119.].map(|left| line(left, 3.5, 4., 4., palette.text));
    div()
        .absolute()
        .top_0()
        .left_0()
        .w_full()
        .h(px(BAR_HEIGHT))
        .bg(hsla(palette.nav_highlight))
        .child(logo)
        .children(dots)
        .child(line(138., 4., 20., 3., palette.muted))
}

fn open_menu(menu: MenuPicture, cx: &App) -> Div {
    let palette = cx.palette();
    let separator = |top: f32| line(7., top, INSIDE, 1., palette.border_strong);
    let last = |top: f32| line(8., top, 40., 3., palette.muted);
    let height = match menu {
        MenuPicture::WithoutPractice => 41.,
        MenuPicture::WithPractice => 61.,
    };
    let place = Place {
        left: 30.,
        top: BAR_HEIGHT + 2.,
        width: MENU_WIDTH,
        height,
    };
    let drawn = at(place)
        .rounded(px(4.))
        .border_1()
        .border_color(hsla(palette.border_strong))
        .bg(hsla(palette.fill))
        .children(at_work(7., 70., 22., cx))
        .children(at_work(17., 54., 30., cx))
        .child(separator(26.));
    match menu {
        MenuPicture::WithoutPractice => drawn.child(last(32.)),
        MenuPicture::WithPractice => drawn
            .child(practice_item(cx))
            .child(separator(46.))
            .child(last(52.)),
    }
}

fn at_work(top: f32, title: f32, aside: f32, cx: &App) -> [Div; 3] {
    let palette = cx.palette();
    let aside_left = MENU_WIDTH - 8. - aside;
    [
        line(8., top - 1., 5., 5., palette.tako_blue_text),
        line(17., top, title, 3., palette.muted),
        line(aside_left, top, aside, 3., palette.border_strong),
    ]
}

fn practice_item(cx: &App) -> Div {
    let place = Place {
        left: 3.,
        top: 30.,
        width: MENU_WIDTH - 8.,
        height: 13.,
    };
    at(place)
        .rounded(px(3.))
        .bg(hsla(PICKED))
        .flex()
        .items_center()
        .gap(px(5.))
        .px(px(5.))
        .text_role(TextRole::Section, cx)
        .text_size(px(TINY))
        .line_height(px(13.))
        .text_color(hsla(ON_PICKED))
        .child("?")
        .child(
            div()
                .w(px(88.))
                .h(px(3.))
                .rounded_full()
                .bg(hsla(ON_PICKED)),
        )
}
