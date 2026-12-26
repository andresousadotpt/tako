use gpui::prelude::FluentBuilder;
use gpui::{App, Div, InteractiveElement, ParentElement, Styled, div, px, relative};

use crate::settings_page::labels::privacy as labels;
use crate::tako_home::sizes::{Part, Sizes};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const THICKNESS: f32 = 12.;
const ROUNDING: f32 = 6.;
const DOT: f32 = 8.;
const NARROWEST_PART: f32 = 2.;

pub fn bar(sizes: Option<&Sizes>, cx: &App) -> Div {
    let palette = cx.palette();
    let track = div()
        .flex()
        .h(px(THICKNESS))
        .w_full()
        .rounded(px(ROUNDING))
        .gap(px(2.));
    let Some(sizes) = sizes else {
        return track.bg(hsla(palette.border));
    };
    let total = sizes.total().max(1) as f32;
    let filled = filled(sizes);
    let last = filled.len().saturating_sub(1);
    track.children(filled.into_iter().enumerate().map(|(place, part)| {
        div()
            .h_full()
            .flex_basis(relative(sizes.of(part) as f32 / total))
            .flex_shrink_1()
            .min_w(px(NARROWEST_PART))
            .bg(hsla(palette.sizes[part as usize]))
            .when(place == 0, |first| first.rounded_l(px(ROUNDING)))
            .when(place == last, |last| last.rounded_r(px(ROUNDING)))
    }))
}

pub fn legend(sizes: Option<&Sizes>, cx: &App) -> Div {
    let palette = cx.palette();
    let parts = sizes.into_iter().flat_map(|sizes| {
        filled(sizes).into_iter().map(move |part| {
            div()
                .debug_selector(move || format!("size-of-{}", labels::part(part)))
                .flex()
                .items_center()
                .gap(px(6.))
                .child(
                    div()
                        .size(px(DOT))
                        .rounded_full()
                        .bg(hsla(palette.sizes[part as usize])),
                )
                .child(
                    div()
                        .text_color(hsla(palette.text_soft))
                        .child(labels::part(part)),
                )
                .child(labels::size(sizes.of(part)))
        })
    });
    div()
        .flex()
        .flex_wrap()
        .min_h(px(15.))
        .gap_x(px(26.))
        .gap_y_1()
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(palette.muted))
        .children(parts)
}

fn filled(sizes: &Sizes) -> Vec<Part> {
    Part::ALL
        .into_iter()
        .filter(|part| sizes.of(*part) > 0)
        .collect()
}
