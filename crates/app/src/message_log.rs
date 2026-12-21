use std::cell::Cell;
use std::ops::RangeInclusive;
use std::rc::Rc;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, Bounds, Context, Hsla, InteractiveElement, IntoElement, ParentElement, Pixels,
    Point, ScrollEvent, ScrollHandle, SharedString, Size, StatefulInteractiveElement,
    StyleRefinement, Styled, div, point, px,
};
use gpui_component::Sizable;
use gpui_component::button::{Button, ButtonCustomVariant, ButtonVariants};
use gpui_component::scroll::{Scrollbar, ScrollbarHandle, ScrollbarMode};
use gpui_component::text::{TextView, TextViewStyle};

use crate::labels;
use crate::session_view::SessionView;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

pub const FOLDED_LINES: usize = 6;
const LINE_HEIGHT: Pixels = px(20.);
const SCROLL_BAR_WIDTH: Pixels = px(6.);
const SCROLL_BAR_RADIUS: Pixels = px(3.);
const HALF_A_PIXEL: Pixels = px(0.5);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Log {
    pub fence: String,
    pub lines: Vec<String>,
}

impl Log {
    fn folds(&self) -> bool {
        self.lines.len() > FOLDED_LINES
    }
}

#[derive(Clone)]
struct LineScroll {
    handle: ScrollHandle,
    leftover: Rc<Cell<Pixels>>,
}

impl LineScroll {
    fn at_the_end() -> LineScroll {
        let handle = ScrollHandle::new();
        handle.scroll_to_bottom();
        LineScroll {
            handle,
            leftover: Rc::default(),
        }
    }

    fn is_at_the_end(&self) -> bool {
        (self.handle.offset().y + self.handle.max_offset().y).abs() < HALF_A_PIXEL
    }

    fn scroll_by(&self, distance: Pixels) -> bool {
        let (lines, leftover) = whole_lines(self.leftover.get() + distance);
        self.leftover.set(leftover);
        let before = self.handle.offset();
        let after = (before.y + LINE_HEIGHT * lines).clamp(-self.handle.max_offset().y, px(0.));
        if lines != 0. && after == before.y {
            self.leftover.set(px(0.));
        }
        self.handle.set_offset(point(before.x, after));
        after != before.y
    }

    fn rows(&self) -> f32 {
        (self.handle.bounds().size.height / LINE_HEIGHT).round()
    }

    fn lines_in_view(&self) -> Option<RangeInclusive<usize>> {
        let top = self.handle.bounds().top() - self.handle.offset().y;
        let bottom = top + self.handle.bounds().size.height;
        let in_view = |line: &usize| {
            self.handle.bounds_for_item(*line).is_some_and(|line| {
                line.bottom() > top + HALF_A_PIXEL && line.top() < bottom - HALF_A_PIXEL
            })
        };
        let lines = 0..self.handle.children_count();
        let first = lines.clone().find(in_view)?;
        let last = lines.rev().find(in_view)?;
        Some(first + 1..=last + 1)
    }
}

impl ScrollbarHandle for LineScroll {
    fn viewport_bounds(&self) -> Bounds<Pixels> {
        self.handle.bounds()
    }

    fn offset(&self) -> Point<Pixels> {
        self.handle.offset()
    }

    fn set_offset(&self, offset: Point<Pixels>) {
        let line = (offset.y / LINE_HEIGHT).round();
        self.handle.set_offset(point(offset.x, LINE_HEIGHT * line));
    }

    fn content_size(&self) -> Size<Pixels> {
        self.handle.content_size()
    }
}

fn whole_lines(distance: Pixels) -> (f32, Pixels) {
    let lines = (distance / LINE_HEIGHT).trunc();
    (lines, distance - LINE_HEIGHT * lines)
}

pub struct LogState {
    open: bool,
    rows: usize,
    in_view: Option<RangeInclusive<usize>>,
    scroll: LineScroll,
}

impl Default for LogState {
    fn default() -> LogState {
        LogState {
            open: false,
            rows: FOLDED_LINES,
            in_view: None,
            scroll: LineScroll::at_the_end(),
        }
    }
}

impl LogState {
    pub fn toggle(&mut self) {
        self.open = !self.open;
        self.in_view = None;
        self.scroll = LineScroll::at_the_end();
    }

    pub fn scroll_by(&self, distance: Pixels) -> bool {
        self.scroll.scroll_by(distance)
    }

    pub fn fit(&mut self, free: Pixels) -> bool {
        let rows = rows_that_fit(self.scroll.rows(), free);
        let in_view = self.scroll.lines_in_view();
        if rows == self.rows && in_view == self.in_view {
            return false;
        }
        if rows != self.rows && self.scroll.is_at_the_end() {
            self.scroll.handle.scroll_to_bottom();
        }
        self.rows = rows;
        self.in_view = in_view;
        true
    }

    fn title(&self, lines: usize) -> String {
        match &self.in_view {
            Some(in_view) if self.open && *in_view != (1..=lines) => {
                labels::log_title_in_view(lines, in_view)
            }
            _ => labels::log_title(lines),
        }
    }

    #[cfg(test)]
    pub fn in_view(&self) -> Option<RangeInclusive<usize>> {
        self.in_view.clone()
    }
}

fn rows_that_fit(rows: f32, free: Pixels) -> usize {
    (rows + (free / LINE_HEIGHT).floor()).max(1.) as usize
}

pub fn render(log: &Log, state: &LogState, cx: &Context<SessionView>) -> AnyElement {
    let palette = cx.palette();
    let hidden = if log.folds() && !state.open {
        log.lines.len() - FOLDED_LINES
    } else {
        0
    };
    div()
        .debug_selector(|| "message-log".to_string())
        .flex()
        .flex_col()
        .flex_none()
        .gap(px(8.))
        .px(px(12.))
        .py(px(10.))
        .rounded(px(6.))
        .bg(hsla(palette.log_box))
        .text_role(TextRole::Mono, cx)
        .line_height(LINE_HEIGHT)
        .text_color(hsla(palette.log_text))
        .when(!log.folds(), |log_box| log_box.gap_0())
        .child(head(log, state, cx))
        .when(hidden > 0, |log_box| {
            log_box.child(
                div()
                    .debug_selector(|| "earlier-lines".to_string())
                    .text_color(hsla(palette.log_muted))
                    .child(labels::earlier_lines(hidden)),
            )
        })
        .child(lines(log, hidden, state, cx))
        .into_any_element()
}

fn head(log: &Log, state: &LogState, cx: &Context<SessionView>) -> AnyElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .child(state.title(log.lines.len()))
        .when(log.folds(), |head| {
            head.child(fold_button(log.lines.len(), state.open, cx))
        })
        .into_any_element()
}

fn fold_button(lines: usize, open: bool, cx: &Context<SessionView>) -> Button {
    let palette = cx.palette();
    let label = if open {
        labels::show_last_lines(FOLDED_LINES)
    } else {
        labels::show_all_lines(lines)
    };
    Button::new("fold-log")
        .debug_selector(|| "fold-log".to_string())
        .custom(
            ButtonCustomVariant::new(cx)
                .color(hsla(palette.log_control))
                .foreground(hsla(palette.log_control_text))
                .hover(hsla(palette.log_track))
                .active(hsla(palette.log_track)),
        )
        .xsmall()
        .bg(hsla(palette.log_control))
        .border_1()
        .border_color(hsla(palette.log_control_border))
        .h(px(23.))
        .px_2()
        .rounded(px(6.))
        .text_role(TextRole::Detail, cx)
        .label(label)
        .on_click(cx.listener(|view, _, _, cx| view.toggle_log(cx)))
}

fn lines(log: &Log, hidden: usize, state: &LogState, cx: &Context<SessionView>) -> AnyElement {
    let palette = cx.palette();
    let shown = log.lines.iter().enumerate().skip(hidden);
    let text = div()
        .id("log-lines")
        .debug_selector(|| "log-lines".to_string())
        .flex()
        .flex_col()
        .w_full()
        .max_h(LINE_HEIGHT * state.rows as f32)
        .overflow_hidden()
        .track_scroll(&state.scroll.handle)
        .pr(px(18.))
        .children(shown.map(|(index, text)| line(index, text, &log.fence, hsla(palette.log_text))))
        .on_scroll(cx.listener(|view, event: &ScrollEvent, _, cx| {
            view.scroll_log(event.delta.pixel_delta(LINE_HEIGHT).y, cx);
            cx.stop_propagation();
        }));
    let scroll_bar = Scrollbar::vertical(&state.scroll)
        .id("log-scroll-bar")
        .mode(ScrollbarMode::Always)
        .styles(|styles| {
            let thumb = hsla(palette.log_muted);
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
                        .radius(SCROLL_BAR_RADIUS)
                })
                .thumb_hover(|style| style.bg(thumb))
                .thumb_active(|style| style.bg(thumb))
        });
    let scrolls = state.scroll.handle.max_offset().y > HALF_A_PIXEL;
    div()
        .relative()
        .child(text)
        .when(scrolls, |lines| {
            lines
                .child(
                    div()
                        .debug_selector(|| "log-scroll-track".to_string())
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .right_0()
                        .w(SCROLL_BAR_WIDTH)
                        .rounded(SCROLL_BAR_RADIUS)
                        .bg(hsla(palette.log_track)),
                )
                .child(scroll_bar)
        })
        .into_any_element()
}

fn line(index: usize, text: &str, fence: &str, color: Hsla) -> AnyElement {
    let text = SharedString::from(format!("{fence}\n{text}\n{fence}"));
    div()
        .flex_none()
        .min_h(LINE_HEIGHT)
        .child(
            TextView::markdown(("log-line", index), text)
                .style(TextViewStyle::default().code_block(bare().text_color(color)))
                .selectable(true),
        )
        .into_any_element()
}

fn bare() -> StyleRefinement {
    StyleRefinement::default()
        .p_0()
        .border_0()
        .rounded_none()
        .bg(gpui::transparent_black())
        .line_height(LINE_HEIGHT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_log_takes_the_whole_rows_that_are_free() {
        assert_eq!(rows_that_fit(6., px(199.)), 15);
        assert_eq!(rows_that_fit(15., px(19.)), 15);
        assert_eq!(rows_that_fit(15., px(-1.)), 14);
    }

    #[test]
    fn the_log_keeps_one_row_in_a_tiny_window() {
        assert_eq!(rows_that_fit(6., px(-500.)), 1);
    }

    #[test]
    fn a_small_scroll_waits_until_it_makes_a_whole_line() {
        assert_eq!(whole_lines(px(-12.)), (0., px(-12.)));
        assert_eq!(whole_lines(px(-45.)), (-2., px(-5.)));
    }
}
