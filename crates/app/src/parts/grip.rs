use gpui::{Div, Hsla, ParentElement, Pixels, Styled, div, px};

const DOT: Pixels = px(2.);
const ROWS: usize = 3;
const ROW_GAP: Pixels = px(2.);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GripSize {
    Small,
    Medium,
}

pub fn grip(size: GripSize, color: Hsla) -> Div {
    let (width, inset, columns_apart) = match size {
        GripSize::Small => (px(10.), px(1.), px(4.)),
        GripSize::Medium => (px(24.), px(5.), px(10.)),
    };
    let dot = || div().size(DOT).rounded_full().bg(color);
    let column = || {
        div()
            .flex()
            .flex_col()
            .gap(ROW_GAP)
            .children((0..ROWS).map(|_| dot()))
    };
    div()
        .flex()
        .flex_none()
        .items_center()
        .w(width)
        .pl(inset)
        .gap(columns_apart)
        .child(column())
        .child(column())
}
