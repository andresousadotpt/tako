use gpui::{
    App, Div, InteractiveElement, IntoElement, ParentElement, Pixels, Styled, Window, div, px, rems,
};

use crate::story_files::LineKind;
use crate::theme::{TakoTheme, hsla};

const LIBRARY_PADDING_REMS: f32 = 0.75;
const LIBRARY_BORDER: f32 = 1.;

pub fn row_under(content: Div, under: LineKind, width: Pixels, window: &Window, cx: &App) -> Div {
    let palette = cx.palette();
    let fill = match under {
        LineKind::Removed => palette.error_box,
        LineKind::Added => palette.success_box,
        LineKind::Unchanged => palette.background,
    };
    let padding = rems(LIBRARY_PADDING_REMS).to_pixels(window.rem_size());
    let above = padding + px(LIBRARY_BORDER);
    div().relative().h_0().child(
        content
            .absolute()
            .top(-above)
            .left(-padding)
            .flex()
            .items_center()
            .w(width)
            .h(above * 2.)
            .bg(hsla(fill))
            .block_mouse_except_scroll(),
    )
}

pub fn card_under(card: impl IntoElement, width: Pixels, window: &Window, cx: &App) -> Div {
    let padding = rems(LIBRARY_PADDING_REMS).to_pixels(window.rem_size());
    let above = padding + px(LIBRARY_BORDER);
    let behind = div()
        .absolute()
        .top(-above)
        .bottom(-above)
        .left(-padding)
        .w(width)
        .bg(hsla(cx.palette().background));
    div()
        .relative()
        .w(width - padding * 2.)
        .block_mouse_except_scroll()
        .child(behind)
        .child(div().relative().child(card))
}
