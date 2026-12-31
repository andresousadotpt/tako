use std::sync::Arc;

use gpui::{Context, Div, InteractiveElement, ParentElement, Styled, div, img, px};
use tako_protocol::progress::{NextTentacle, Tentacle};
use tako_terminal::visible;

use super::{Month, ProgressPage};
use crate::labels::progress as labels;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const HALO: f32 = 96.;
const SIZE: f32 = 70.;

pub(super) fn card(month: &Month, cx: &Context<ProgressPage>) -> Div {
    let palette = cx.palette();
    let pet = &month.numbers.pet;
    let halo = div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(HALO))
        .rounded_full()
        .bg(hsla(palette.background))
        .child(img(Arc::clone(&month.pet)).size(px(SIZE)));
    let more = (pet.mastered as usize).saturating_sub(pet.tentacles.len());
    let more = (more > 0).then(|| {
        div()
            .px(px(8.))
            .text_role(TextRole::Small, cx)
            .text_color(hsla(palette.muted))
            .child(labels::and_more(more))
    });
    let names = div()
        .mt(px(3.))
        .flex()
        .flex_wrap()
        .items_center()
        .gap_x(px(6.))
        .gap_y(px(4.))
        .children(pet.tentacles.iter().map(|tentacle| mastered(tentacle, cx)))
        .children(more)
        .children(pet.next.iter().map(|next| next_one(next, cx)));
    div()
        .debug_selector(|| "your-tako".to_string())
        .flex()
        .flex_none()
        .items_center()
        .gap(px(16.))
        .min_h(px(130.))
        .px(px(17.))
        .py(px(16.))
        .rounded(px(10.))
        .border_1()
        .border_color(hsla(palette.ice_strong))
        .bg(hsla(palette.ice))
        .child(halo)
        .child(
            div()
                .flex()
                .flex_col()
                .self_start()
                .flex_1()
                .min_w_0()
                .gap(px(5.))
                .child(
                    div()
                        .text_role(TextRole::Heading, cx)
                        .text_color(hsla(palette.text))
                        .child(labels::has_tentacles(pet.tentacles.len())),
                )
                .child(
                    div()
                        .text_role(TextRole::Detail, cx)
                        .text_color(hsla(palette.text))
                        .child(labels::how_it_grows(pet)),
                )
                .child(names),
        )
}

fn pill(name: String, cx: &Context<ProgressPage>) -> Div {
    div()
        .flex()
        .items_center()
        .max_w_full()
        .h(px(18.))
        .px(px(8.))
        .rounded_full()
        .text_role(TextRole::Small, cx)
        .child(div().min_w_0().truncate().child(name))
}

fn mastered(tentacle: &Tentacle, cx: &Context<ProgressPage>) -> Div {
    let palette = cx.palette();
    let pill = pill(visible(&tentacle.concept), cx);
    if tentacle.check_is_due {
        pill.bg(hsla(palette.ice_strong))
            .text_color(hsla(palette.tako_blue_text))
    } else {
        pill.text_role(TextRole::Section, cx)
            .bg(hsla(palette.tako_blue))
            .text_color(hsla(palette.on_tako_blue))
    }
}

fn next_one(next: &NextTentacle, cx: &Context<ProgressPage>) -> Div {
    let palette = cx.palette();
    let says = labels::levels_to_go(&visible(&next.concept), next.levels_to_go);
    pill(says, cx)
        .debug_selector(|| "next-tentacle".to_string())
        .border_1()
        .border_dashed()
        .border_color(hsla(palette.tako_blue_text))
        .text_color(hsla(palette.tako_blue_text))
}
