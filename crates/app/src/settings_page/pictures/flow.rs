use gpui::{App, Div, InteractiveElement, ParentElement, SharedString, Styled, div, px};

use crate::settings_page::labels::privacy as labels;
use crate::settings_page::pictures::DRAWING_WIDTH;
use crate::settings_page::pictures::arrow::{arrow, edge_of_your_mac};
use crate::settings_page::pictures::place::{Place, at};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const ABOVE_THE_BOXES: f32 = 21.;
const BOX_HEIGHT: f32 = 26.;
const BOX_STEP: f32 = 34.;
const PROMPTS_HEIGHT: f32 = 30.;
const ARROW_HEIGHT: f32 = 12.;
const EDGE: f32 = 270.;
const PROVIDERS: f32 = 300.;
const BELOW_THE_BOXES: f32 = 9.;

pub fn draw(agents: Vec<String>, cx: &App) -> Div {
    let boxes = agents.len().max(1) as f32 * BOX_STEP - (BOX_STEP - BOX_HEIGHT);
    let middle = ABOVE_THE_BOXES + boxes / 2.;
    let bottom = ABOVE_THE_BOXES + boxes;
    let prompts = Place {
        left: 0.,
        top: middle - PROMPTS_HEIGHT / 2.,
        width: 172.,
        height: PROMPTS_HEIGHT,
    };
    let providers = agents.into_iter().enumerate().map(|(place, agent)| {
        let provider = Place {
            left: PROVIDERS,
            top: ABOVE_THE_BOXES + place as f32 * BOX_STEP,
            width: 130.,
            height: BOX_HEIGHT,
        };
        let name = format!("sends-to-{agent}");
        named_box(provider, agent, cx).debug_selector(move || name)
    });
    div()
        .relative()
        .mt(px(-2.))
        .w(px(DRAWING_WIDTH))
        .h(px(bottom))
        .child(caption(0., labels::YOUR_MAC, cx))
        .child(caption(PROVIDERS, labels::EACH_PROVIDER, cx))
        .child(
            edge_of_your_mac(cx)
                .left(px(EDGE))
                .top_0()
                .h(px(bottom + BELOW_THE_BOXES)),
        )
        .child(named_box(prompts, labels::YOUR_PROMPTS_AND_CODE, cx))
        .child(
            arrow(106., cx)
                .absolute()
                .left(px(182.))
                .top(px(middle - ARROW_HEIGHT / 2.)),
        )
        .children(providers)
}

pub fn beside_the_edge(text: &'static str, cx: &App) -> Div {
    let place = Place {
        left: PROVIDERS,
        top: ABOVE_THE_BOXES,
        width: DRAWING_WIDTH - PROVIDERS,
        height: BOX_HEIGHT,
    };
    at(place)
        .flex()
        .items_center()
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(cx.palette().muted))
        .child(text)
}

fn caption(left: f32, text: &'static str, cx: &App) -> Div {
    div()
        .absolute()
        .left(px(left))
        .top_0()
        .text_role(TextRole::Small, cx)
        .text_color(hsla(cx.palette().muted))
        .child(text)
}

fn named_box(place: Place, name: impl Into<SharedString>, cx: &App) -> Div {
    let palette = cx.palette();
    at(place)
        .flex()
        .items_center()
        .justify_center()
        .px_2()
        .rounded(px(6.))
        .border_1()
        .border_color(hsla(palette.border_strong))
        .bg(hsla(palette.background))
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(palette.text))
        .child(div().truncate().child(name.into()))
}
