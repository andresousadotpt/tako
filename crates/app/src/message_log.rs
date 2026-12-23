use std::cell::{Cell, RefCell};
use std::ops::{Range, RangeInclusive};
use std::rc::Rc;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, Bounds, Context, InteractiveElement, IntoElement, ParentElement, Pixels, Point,
    ScrollEvent, ScrollHandle, SharedString, Size, StatefulInteractiveElement, StyleRefinement,
    Styled, Window, div, point, px,
};
use gpui_base::{ElementExt, TextView, TextViewStyle};
use gpui_component::Sizable;
use gpui_component::button::{Button, ButtonCustomVariant, ButtonVariants};
use gpui_component::scroll::{Scrollbar, ScrollbarHandle, ScrollbarMode};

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
    follows_the_end: Rc<Cell<bool>>,
    rows_of_lines: Rc<RefCell<Vec<usize>>>,
}

impl LineScroll {
    fn at_the_end() -> LineScroll {
        let handle = ScrollHandle::new();
        handle.scroll_to_bottom();
        LineScroll {
            handle,
            leftover: Rc::default(),
            follows_the_end: Rc::new(Cell::new(true)),
            rows_of_lines: Rc::default(),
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
        self.move_to(point(before.x, after));
        after != before.y
    }

    fn move_to(&self, offset: Point<Pixels>) {
        self.handle.set_offset(offset);
        self.follows_the_end.set(self.is_at_the_end());
    }

    fn rows(&self) -> f32 {
        (self.handle.bounds().size.height / LINE_HEIGHT).round()
    }

    fn lines_in_view(&self) -> Option<RangeInclusive<usize>> {
        let first_row = (-self.handle.offset().y / LINE_HEIGHT).round() as usize;
        let rows = first_row..first_row + self.rows() as usize;
        lines_on_rows(&self.rows_of_lines.borrow(), rows)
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
        self.move_to(point(offset.x, LINE_HEIGHT * line));
    }

    fn content_size(&self) -> Size<Pixels> {
        self.handle.content_size()
    }
}

fn whole_lines(distance: Pixels) -> (f32, Pixels) {
    let lines = (distance / LINE_HEIGHT).trunc();
    (lines, distance - LINE_HEIGHT * lines)
}

fn lines_on_rows(rows_of_lines: &[usize], rows: Range<usize>) -> Option<RangeInclusive<usize>> {
    let mut next_row = 0;
    let mut on_rows = (1..).zip(rows_of_lines).filter_map(|(line, height)| {
        let first_row = next_row;
        next_row += height;
        (first_row < rows.end && next_row > rows.start).then_some(line)
    });
    let first = on_rows.next()?;
    Some(first..=on_rows.last().unwrap_or(first))
}

fn count_rows(text: SharedString, width: Pixels, window: &Window) -> Vec<usize> {
    let style = window.text_style();
    let font_size = style.font_size.to_pixels(window.rem_size());
    let run = style.to_run(text.len());
    window
        .text_system()
        .shape_text(text, font_size, &[run], Some(width), None)
        .map(|lines| {
            lines
                .iter()
                .map(|line| line.wrap_boundaries().len() + 1)
                .collect()
        })
        .unwrap_or_default()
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
        let end_moved = rows != self.rows || !self.scroll.is_at_the_end();
        let leaves_the_end = end_moved && self.scroll.follows_the_end.get();
        if leaves_the_end {
            self.scroll.handle.scroll_to_bottom();
        }
        if rows == self.rows && in_view == self.in_view && !leaves_the_end {
            return false;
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
    let shown = SharedString::from(log.lines[hidden..].join("\n"));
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
        .child(output(shown, hidden, log, state, cx))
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

fn output(
    shown: SharedString,
    hidden: usize,
    log: &Log,
    state: &LogState,
    cx: &Context<SessionView>,
) -> AnyElement {
    let palette = cx.palette();
    let style = TextViewStyle::default()
        .with_selection(hsla(palette.log_selection))
        .with_code_block(bare().text_color(hsla(palette.log_text)));
    let fenced = format!("{fence}\n{shown}\n{fence}", fence = log.fence);
    let rows_of_lines = state.scroll.rows_of_lines.clone();
    div()
        .flex_none()
        .w_full()
        .child(TextView::markdown(("log-text", hidden), fenced).style(style))
        .on_prepaint(move |bounds, window, _| {
            rows_of_lines.replace(count_rows(shown, bounds.size.width, window));
        })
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
    fn a_line_that_wraps_is_one_line_on_several_rows() {
        let rows_of_lines = [1, 3, 1, 1];
        assert_eq!(lines_on_rows(&rows_of_lines, 0..1), Some(1..=1));
        assert_eq!(lines_on_rows(&rows_of_lines, 2..4), Some(2..=2));
        assert_eq!(lines_on_rows(&rows_of_lines, 3..5), Some(2..=3));
        assert_eq!(lines_on_rows(&rows_of_lines, 0..9), Some(1..=4));
        assert_eq!(lines_on_rows(&[], 0..9), None);
    }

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
