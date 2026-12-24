use gpui::prelude::FluentBuilder;
use gpui::{
    App, FocusHandle, InteractiveElement, IntoElement, KeyBinding, KeyDownEvent, ParentElement,
    Pixels, ScrollHandle, StatefulInteractiveElement, Styled, WeakEntity, div, point, px,
};
use tako_protocol::permission::PermissionId;

use super::subject_box_id;
use crate::parts::scroll_bar::scroll_bar;
use crate::plan_card::{FocusNext, FocusPrevious};
use crate::session_view::SessionView;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const KEY_CONTEXT: &str = "PromptBox";
const LINE_HEIGHT: Pixels = px(18.);
const ABOVE_AND_BELOW: Pixels = px(7.);
const BORDER: Pixels = px(1.);
const FEWEST_LINES: usize = 2;
pub const TALLEST: Pixels = px(170.);
pub const SCROLL_BAR_WIDTH: Pixels = px(5.);

pub fn bind_keys(cx: &mut App) {
    let context = Some(KEY_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("tab", FocusNext, context),
        KeyBinding::new("shift-tab", FocusPrevious, context),
    ]);
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Drawn {
    pub lines: usize,
    pub scrolls: bool,
}

pub struct SubjectBox {
    scroll: ScrollHandle,
    focus: FocusHandle,
    drawn: Drawn,
}

impl SubjectBox {
    pub fn new(cx: &App) -> SubjectBox {
        SubjectBox {
            scroll: ScrollHandle::new(),
            focus: cx.focus_handle().tab_index(0).tab_stop(true),
            drawn: Drawn::default(),
        }
    }

    pub fn drawn(&self) -> Drawn {
        self.drawn
    }

    pub fn measure(&mut self) -> bool {
        let hidden = self.scroll.max_offset().y;
        let text = self.scroll.bounds().size.height + hidden - ABOVE_AND_BELOW * 2.;
        let drawn = Drawn {
            lines: (text / LINE_HEIGHT).round() as usize,
            scrolls: hidden >= px(1.),
        };
        let changed = drawn != self.drawn;
        self.drawn = drawn;
        changed
    }

    #[cfg(test)]
    pub fn scrolled(&self) -> Pixels {
        -self.scroll.offset().y
    }
}

pub fn render(
    permission: &PermissionId,
    subject: String,
    state: &SubjectBox,
    view: WeakEntity<SessionView>,
    cx: &App,
) -> impl IntoElement {
    let palette = cx.palette();
    let focus_ring = hsla(palette.active);
    let selector = subject_box_id(permission);
    let measured = permission.clone();
    let scroll = state.scroll.clone();
    div()
        .on_children_prepainted(move |_, _, cx| {
            view.update(cx, |view, cx| view.measure_prompt(&measured, cx))
                .ok();
        })
        .id(selector.clone())
        .debug_selector({
            let selector = selector.clone();
            move || selector
        })
        .key_context(KEY_CONTEXT)
        .when(state.drawn.scrolls, |subject_box| {
            subject_box
                .track_focus(&state.focus)
                .focus_visible(move |style| style.border_color(focus_ring))
        })
        .on_key_down(move |event: &KeyDownEvent, window, cx| {
            if scroll_with_key(&scroll, event) {
                cx.stop_propagation();
                window.refresh();
            }
        })
        .relative()
        .flex()
        .flex_col()
        .min_h(height_of(subject.lines().count().min(FEWEST_LINES)))
        .max_h(TALLEST)
        .rounded(px(6.))
        .border_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.sidebar))
        .child(
            div()
                .id("text")
                .min_h_0()
                .overflow_y_scroll()
                .track_scroll(&state.scroll)
                .child(
                    div()
                        .px(px(10.))
                        .py(ABOVE_AND_BELOW)
                        .text_role(TextRole::Mono, cx)
                        .line_height(LINE_HEIGHT)
                        .text_color(hsla(palette.text))
                        .child(subject),
                ),
        )
        .child(scroll_bar(
            format!("{selector}-scroll-bar"),
            &state.scroll,
            SCROLL_BAR_WIDTH,
            cx,
        ))
}

fn height_of(lines: usize) -> Pixels {
    LINE_HEIGHT * lines as f32 + (ABOVE_AND_BELOW + BORDER) * 2.
}

fn scroll_with_key(scroll: &ScrollHandle, event: &KeyDownEvent) -> bool {
    if event.keystroke.modifiers.modified() {
        return false;
    }
    let end = scroll.max_offset().y;
    let page = scroll.bounds().size.height - LINE_HEIGHT;
    let distance = match event.keystroke.key.as_str() {
        "down" => LINE_HEIGHT,
        "up" => -LINE_HEIGHT,
        "pagedown" | "space" => page,
        "pageup" => -page,
        "end" => end,
        "home" => -end,
        _ => return false,
    };
    let from = scroll.offset();
    scroll.set_offset(point(from.x, from.y - distance));
    true
}
