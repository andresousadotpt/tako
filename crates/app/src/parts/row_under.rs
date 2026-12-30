use std::collections::HashSet;

use gpui::{
    AnyElement, App, Div, ElementId, InteractiveElement, IntoElement, ParentElement, Pixels,
    Styled, Window, div, px, rems,
};
use gpui_component::diff::DiffAnnotation;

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

pub struct LaterRows(HashSet<ElementId>);

impl LaterRows {
    pub fn of(rows: &[DiffAnnotation]) -> LaterRows {
        let mut lines_with_a_row = HashSet::new();
        let later = rows
            .iter()
            .filter(|row| !lines_with_a_row.insert(row.position()))
            .map(|row| row.id().clone())
            .collect();
        LaterRows(later)
    }

    pub fn add_the_missing_border(&self, row: &DiffAnnotation, drawn: AnyElement) -> AnyElement {
        if !self.0.contains(row.id()) {
            return drawn;
        }
        div().pt(px(LIBRARY_BORDER)).child(drawn).into_any_element()
    }
}
