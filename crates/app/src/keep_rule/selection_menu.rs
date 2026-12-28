use gpui::{
    Anchor, ClipboardItem, Context, EventEmitter, FocusHandle, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Pixels, Point, Render, StatefulInteractiveElement, Window,
    anchored, deferred, div, px,
};
use tako_protocol::storage::RepoId;

use super::Line;
use crate::labels::keep_rule as labels;
use crate::parts::menu::{MenuRow, menu_box, menu_row};

const WIDTH: f32 = 176.;
const WINDOW_MARGIN: f32 = 8.;
const PRIORITY: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selected {
    pub text: String,
    pub line: Line,
    pub repo: Option<RepoId>,
}

pub struct KeepThis(pub Selected);

impl EventEmitter<KeepThis> for SelectionMenu {}

struct Open {
    selected: Selected,
    position: Point<Pixels>,
    focus: FocusHandle,
    focus_before: Option<FocusHandle>,
}

#[derive(Default)]
pub struct SelectionMenu {
    open: Option<Open>,
}

impl SelectionMenu {
    pub fn open(
        &mut self,
        selected: Selected,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<SelectionMenu>,
    ) {
        let focus = cx.focus_handle();
        let focus_before = window.focused(cx);
        focus.focus(window, cx);
        self.open = Some(Open {
            selected,
            position,
            focus,
            focus_before,
        });
        cx.notify();
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<SelectionMenu>) -> Option<Selected> {
        let open = self.open.take()?;
        if let Some(before) = &open.focus_before {
            before.focus(window, cx);
        }
        cx.notify();
        Some(open.selected)
    }

    fn copy(&mut self, window: &mut Window, cx: &mut Context<SelectionMenu>) {
        if let Some(selected) = self.close(window, cx) {
            cx.write_to_clipboard(ClipboardItem::new_string(selected.text));
        }
    }

    fn keep(&mut self, window: &mut Window, cx: &mut Context<SelectionMenu>) {
        if let Some(selected) = self.close(window, cx) {
            cx.emit(KeepThis(selected));
        }
    }

    fn menu(&self, open: &Open, cx: &Context<SelectionMenu>) -> impl IntoElement {
        let copy = menu_row(
            line("copy-the-selection", labels::COPY, labels::COPY_KEYS),
            cx,
        )
        .on_click(cx.listener(|menu, _, window, cx| menu.copy(window, cx)));
        let keep = open.selected.repo.as_ref().map(|_| {
            menu_row(line("keep-the-selection", labels::KEEP_THIS, ""), cx)
                .on_click(cx.listener(|menu, _, window, cx| menu.keep(window, cx)))
        });
        let menu = menu_box("selection-menu", WIDTH, cx)
            .track_focus(&open.focus)
            .on_key_down(cx.listener(|menu, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    menu.close(window, cx);
                }
            }))
            .on_mouse_down_out(cx.listener(|menu, _, window, cx| {
                menu.close(window, cx);
            }))
            .child(copy)
            .children(keep);
        deferred(
            anchored()
                .position(open.position)
                .anchor(Anchor::TopLeft)
                .snap_to_window_with_margin(px(WINDOW_MARGIN))
                .child(menu),
        )
        .with_priority(PRIORITY)
    }
}

fn line(id: &'static str, label: &'static str, keys: &'static str) -> MenuRow {
    MenuRow {
        id,
        label,
        keys,
        is_on: true,
    }
}

impl Render for SelectionMenu {
    fn render(&mut self, _: &mut Window, cx: &mut Context<SelectionMenu>) -> impl IntoElement {
        div().children(self.open.as_ref().map(|open| self.menu(open, cx)))
    }
}
