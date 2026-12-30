use gpui::{Div, Hsla, ParentElement, Styled, div, px, relative};

pub fn progress_bar(share: f32, track: Hsla, done: Hsla) -> Div {
    div().h(px(4.)).w_full().rounded_full().bg(track).child(
        div()
            .h_full()
            .w(relative(share.clamp(0.0, 1.0)))
            .rounded_full()
            .bg(done),
    )
}
