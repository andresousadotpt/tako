use gpui::{
    Action, Anchor, AnyElement, Context, FocusHandle, Focusable, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Pixels, Point, StatefulInteractiveElement, Window, anchored,
    deferred, px,
};
use gpui_component::input::{Copy, Cut, Paste};

use crate::editor::labels;
use crate::editor::view::EditorView;
use crate::parts::menu::{MenuRow, menu_box, menu_row};

const WIDTH: f32 = 218.;
const WINDOW_MARGIN: f32 = 8.;
const PRIORITY: usize = 200;

pub struct OpenMenu {
    position: Point<Pixels>,
    focus: FocusHandle,
    has_selection: bool,
    is_read_only: bool,
}

struct Row {
    shown: MenuRow,
    action: fn() -> Box<dyn Action>,
}

impl OpenMenu {
    fn rows(&self) -> [Row; 3] {
        let can_edit = !self.is_read_only;
        let row = |id, label, keys, is_on, action| Row {
            shown: MenuRow {
                id,
                label,
                keys,
                is_on,
            },
            action,
        };
        [
            row(
                "editor-cut",
                labels::CUT,
                "⌘X",
                can_edit && self.has_selection,
                || Box::new(Cut),
            ),
            row(
                "editor-copy",
                labels::COPY,
                "⌘C",
                self.has_selection,
                || Box::new(Copy),
            ),
            row("editor-paste", labels::PASTE, "⌘V", can_edit, || {
                Box::new(Paste)
            }),
        ]
    }

    pub fn render(&self, cx: &Context<EditorView>) -> AnyElement {
        let menu = menu_box("editor-menu", WIDTH, cx)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|view, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    view.close_menu(window, cx);
                }
            }))
            .on_mouse_down_out(cx.listener(|view, _, window, cx| view.close_menu(window, cx)))
            .children(self.rows().map(|row| {
                let (is_on, action) = (row.shown.is_on, row.action);
                menu_row(row.shown, cx).on_click(cx.listener(move |view, _, window, cx| {
                    if is_on {
                        view.run_from_the_menu(action(), window, cx);
                    }
                }))
            }));
        deferred(
            anchored()
                .position(self.position)
                .anchor(Anchor::TopLeft)
                .snap_to_window_with_margin(px(WINDOW_MARGIN))
                .child(menu),
        )
        .with_priority(PRIORITY)
        .into_any_element()
    }
}

impl EditorView {
    pub(super) fn open_menu(&mut self, window: &mut Window, cx: &mut Context<EditorView>) {
        let Some(file) = self.shown_file() else {
            return;
        };
        let is_read_only = file.is_read_only();
        let has_selection = !file.text.read(cx).selected_range().is_empty();
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        self.menu = Some(OpenMenu {
            position: window.mouse_position(),
            focus,
            has_selection,
            is_read_only,
        });
        cx.notify();
    }

    fn close_menu(&mut self, window: &mut Window, cx: &mut Context<EditorView>) {
        if self.menu.take().is_some() {
            self.focus_the_text(window, cx);
            cx.notify();
        }
    }

    fn run_from_the_menu(
        &mut self,
        action: Box<dyn Action>,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        self.close_menu(window, cx);
        if let Some(file) = self.shown_file() {
            let text = file.text.focus_handle(cx);
            window.defer(cx, move |window, cx| {
                text.dispatch_action(action.as_ref(), window, cx)
            });
        }
    }
}
