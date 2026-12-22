use gpui::{
    AnyElement, App, Bounds, InteractiveElement, IntoElement, ParentElement, Pixels, Point,
    ScrollEvent, ScrollHandle, Size, StatefulInteractiveElement, Styled, div, point, px, size,
};
use gpui_component::scroll::{Scrollbar, ScrollbarHandle, ScrollbarMode};

use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const ROWS_WITH_NO_BOX: usize = 8;
const CHARACTERS_IN_A_ROW: usize = 76;
const LINE_HEIGHT: Pixels = px(15.);
const BOX_HEIGHT: Pixels = px(130.);
const SCROLL_BAR_WIDTH: Pixels = px(6.);
const SCROLL_BAR_INSET: Pixels = px(4.);

pub fn is_long(output: &str) -> bool {
    let rows = |line: &str| line.chars().count().div_ceil(CHARACTERS_IN_A_ROW).max(1);
    output.lines().map(rows).sum::<usize>() > ROWS_WITH_NO_BOX
}

pub fn short_output(output: String, cx: &App) -> AnyElement {
    div()
        .w_full()
        .pt(px(8.))
        .text_role(TextRole::MonoSmall, cx)
        .text_color(hsla(cx.palette().muted))
        .child(output)
        .into_any_element()
}

pub fn output_box(output: String, scroll: &ScrollHandle, cx: &App) -> AnyElement {
    let palette = cx.palette();
    let text = div()
        .id("changes-output")
        .debug_selector(|| "changes-output".to_string())
        .size_full()
        .overflow_hidden()
        .track_scroll(scroll)
        .on_scroll({
            let scroll = scroll.clone();
            move |event: &ScrollEvent, window, cx| {
                if scroll_by(&scroll, event.delta.pixel_delta(LINE_HEIGHT).y) {
                    cx.stop_propagation();
                    window.refresh();
                }
            }
        })
        .child(
            div()
                .debug_selector(|| "changes-output-text".to_string())
                .pl(px(11.))
                .pr(px(16.))
                .py(px(9.))
                .text_role(TextRole::MonoSmall, cx)
                .line_height(LINE_HEIGHT)
                .text_color(hsla(palette.muted))
                .child(output),
        );
    div()
        .debug_selector(|| "changes-output-box".to_string())
        .relative()
        .flex_none()
        .w_full()
        .h(BOX_HEIGHT)
        .mt(px(8.))
        .rounded(px(6.))
        .border_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.subtle))
        .child(text)
        .child(scroll_bar(scroll, cx))
        .into_any_element()
}

fn scroll_by(scroll: &ScrollHandle, distance: Pixels) -> bool {
    let before = scroll.offset();
    let after = (before.y + distance).clamp(-scroll.max_offset().y, px(0.));
    scroll.set_offset(point(before.x, after));
    after != before.y
}

#[derive(Clone)]
struct InsetScroll(ScrollHandle);

impl ScrollbarHandle for InsetScroll {
    fn viewport_bounds(&self) -> Bounds<Pixels> {
        self.0.bounds().inset(SCROLL_BAR_INSET)
    }

    fn offset(&self) -> Point<Pixels> {
        self.0.offset()
    }

    fn set_offset(&self, offset: Point<Pixels>) {
        self.0.set_offset(offset);
    }

    fn content_size(&self) -> Size<Pixels> {
        let content = self.0.content_size();
        size(content.width, content.height - SCROLL_BAR_INSET * 2.)
    }
}

fn scroll_bar(scroll: &ScrollHandle, cx: &App) -> impl IntoElement {
    let thumb = hsla(cx.palette().border_strong);
    Scrollbar::vertical(&InsetScroll(scroll.clone()))
        .id("changes-output-scroll-bar")
        .mode(ScrollbarMode::Always)
        .styles(|styles| {
            let track = gpui::transparent_black();
            styles
                .track(|style| style.width(SCROLL_BAR_WIDTH).bg(track))
                .track_hover(|style| style.bg(track))
                .track_active(|style| style.bg(track))
                .thumb(|style| {
                    style
                        .bg(thumb)
                        .width(SCROLL_BAR_WIDTH)
                        .inset(px(0.))
                        .radius(SCROLL_BAR_WIDTH / 2.)
                })
                .thumb_hover(|style| style.bg(thumb))
                .thumb_active(|style| style.bg(thumb))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_is_long_when_it_takes_more_than_eight_rows() {
        let eight = ["error: bad object"; 8].join("\n");
        assert!(!is_long(&eight));
        assert!(is_long(&format!("{eight}\nfatal: stopped")));
    }

    #[test]
    fn a_line_that_wraps_counts_as_more_rows() {
        let row = "x".repeat(CHARACTERS_IN_A_ROW);
        assert!(!is_long(&row.repeat(8)));
        assert!(is_long(&format!("{}x", row.repeat(8))));
    }
}
