use gpui::{
    AnyElement, App, BoxShadow, Div, FontWeight, Hsla, InteractiveElement, IntoElement,
    ParentElement, Stateful, StatefulInteractiveElement, Styled, deferred, div, point, px,
    relative,
};

use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const LOWEST_TOP: f32 = 245. / 900.;
const PRIORITY: usize = 300;
const SHADOW_OPACITY: f32 = 0.25;
const LONGEST_LIST: f32 = 256.;
const ROW_HEIGHT: f32 = 34.;

pub fn over_the_window(scrim: &'static str, dialog: impl IntoElement, cx: &App) -> AnyElement {
    let palette = cx.palette();
    let scrim = div()
        .id(scrim)
        .absolute()
        .inset_0()
        .flex()
        .flex_col()
        .items_center()
        .occlude()
        .bg(hsla(palette.dim).opacity(palette.dim_alpha))
        .child(div().flex_1().max_h(relative(LOWEST_TOP)))
        .child(dialog)
        .child(div().flex_1());
    deferred(scrim).with_priority(PRIORITY).into_any_element()
}

pub fn dialog_box(id: &'static str, width: f32, cx: &App) -> Stateful<Div> {
    let palette = cx.palette();
    div()
        .flex_none()
        .id(id)
        .debug_selector(move || id.to_string())
        .flex()
        .flex_col()
        .gap(px(14.))
        .w(px(width))
        .px_5()
        .pt_5()
        .pb_4()
        .rounded(px(14.))
        .border_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.raised))
        .shadow(vec![BoxShadow {
            color: Hsla::black().opacity(palette.shadow_alpha.max(SHADOW_OPACITY)),
            offset: point(px(0.), px(24.)),
            blur_radius: px(60.),
            spread_radius: px(0.),
            inset: false,
        }])
        .text_role(TextRole::Body, cx)
        .text_color(hsla(palette.text_soft))
}

pub fn title_line(cx: &App) -> Div {
    div()
        .text_size(px(15.))
        .line_height(px(18.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(hsla(cx.palette().text))
}

pub fn dialog_rows(id: &'static str, rows: impl IntoIterator<Item = Div>, cx: &App) -> AnyElement {
    let palette = cx.palette();
    let border = hsla(palette.border);
    div()
        .id(id)
        .flex()
        .flex_col()
        .max_h(px(LONGEST_LIST))
        .overflow_y_scroll()
        .rounded(px(8.))
        .border_1()
        .border_color(border)
        .bg(hsla(palette.background))
        .children(rows.into_iter().enumerate().map(|(place, row)| {
            let row = row
                .flex()
                .flex_none()
                .items_center()
                .gap_2()
                .h(px(ROW_HEIGHT))
                .px_3();
            if place > 0 {
                row.border_t_1().border_color(border)
            } else {
                row
            }
        }))
        .into_any_element()
}
