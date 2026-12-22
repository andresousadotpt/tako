use gpui::{
    App, BoxShadow, Div, Hsla, InteractiveElement, ParentElement, SharedString, Stateful, Styled,
    div, point, px,
};

use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

pub struct MenuRow {
    pub id: &'static str,
    pub label: &'static str,
    pub keys: &'static str,
    pub is_on: bool,
}

pub fn menu_box(id: &'static str, width: f32, cx: &App) -> Stateful<Div> {
    let palette = cx.palette();
    div()
        .id(id)
        .debug_selector(move || id.to_string())
        .occlude()
        .flex()
        .flex_col()
        .w(px(width))
        .p(px(6.))
        .rounded(px(10.))
        .border_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.raised))
        .shadow(vec![BoxShadow {
            color: Hsla::black().opacity(palette.shadow_alpha),
            offset: point(px(0.), px(8.)),
            blur_radius: px(24.),
            spread_radius: px(0.),
            inset: false,
        }])
}

pub fn menu_row(row: MenuRow, cx: &App) -> Stateful<Div> {
    let palette = cx.palette();
    let hover = hsla(palette.fill);
    let (text, keys) = if row.is_on {
        (palette.text, palette.muted)
    } else {
        (palette.faint, palette.faint)
    };
    let shown = div()
        .id(row.id)
        .debug_selector(move || row.id.to_string())
        .flex()
        .flex_none()
        .items_center()
        .justify_between()
        .h(px(28.))
        .px_2()
        .rounded(px(6.))
        .text_role(TextRole::Body, cx)
        .text_color(hsla(text))
        .child(row.label)
        .child(
            div()
                .text_role(TextRole::Small, cx)
                .text_color(hsla(keys))
                .child(SharedString::from(row.keys)),
        );
    if row.is_on {
        shown.cursor_pointer().hover(move |style| style.bg(hover))
    } else {
        shown
    }
}
