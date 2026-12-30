use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    App, Bounds, InteractiveElement, IntoElement, ParentElement, Pixels,
    StatefulInteractiveElement, Styled, WeakEntity, div, px,
};
use gpui_component::ElementExt;

use crate::labels::activity as texts;
use crate::parts::button::text_button;
use crate::session_view::SessionView;
use crate::text_width::letter_width;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const GAP: Pixels = px(16.);
const EDGE: Pixels = px(12.);

#[derive(Clone, Default)]
pub struct FreeRoom {
    row: Rc<Cell<Bounds<Pixels>>>,
    last_chip: Rc<Cell<Bounds<Pixels>>>,
}

impl FreeRoom {
    pub fn measure_the_row(&self, view: WeakEntity<SessionView>) -> impl IntoElement + use<> {
        measure(Rc::clone(&self.row), view)
    }

    pub fn measure_the_last_chip(&self, view: WeakEntity<SessionView>) -> impl IntoElement + use<> {
        measure(Rc::clone(&self.last_chip), view)
    }

    fn fits(&self, width: Pixels) -> bool {
        let (row, last_chip) = (self.row.get(), self.last_chip.get());
        let is_on_one_line = (row.center().y - last_chip.center().y).abs() < px(1.);
        is_on_one_line && row.right() - last_chip.right() >= width + GAP + EDGE
    }
}

fn measure(
    kept: Rc<Cell<Bounds<Pixels>>>,
    view: WeakEntity<SessionView>,
) -> impl IntoElement + use<> {
    div()
        .absolute()
        .size_full()
        .on_prepaint(move |bounds, window, cx| {
            let before = kept.replace(bounds);
            let is_as_before = before.size == bounds.size && before.origin.x == bounds.origin.x;
            if !is_as_before {
                let view = view.clone();
                window.defer(cx, move |_, cx| {
                    view.update(cx, |_, cx| cx.notify()).ok();
                });
            }
        })
}

pub struct ActionsCount {
    pub count: u32,
    pub room: FreeRoom,
}

impl ActionsCount {
    pub fn render(
        self,
        view: WeakEntity<SessionView>,
        cx: &App,
    ) -> Option<impl IntoElement + use<>> {
        let text = texts::actions_link(self.count);
        let letter = letter_width(px(TextRole::Detail.style().size), cx);
        let width = letter * text.chars().count() as f32;
        if self.count == 0 || !self.room.fits(width) {
            return None;
        }
        let link = text_button(div().id("actions-count"), text.clone(), cx)
            .debug_selector(|| "actions-count".to_string())
            .absolute()
            .right(EDGE)
            .text_role(TextRole::Detail, cx)
            .text_color(hsla(cx.palette().tako_blue_text))
            .child(text)
            .on_click(move |_, _, cx| {
                view.update(cx, |view, cx| view.show_the_activity(cx)).ok();
            });
        Some(link)
    }
}
