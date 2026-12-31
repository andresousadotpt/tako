use gpui::{
    Anchor, AnyElement, ClipboardItem, Context, Div, FocusHandle, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Pixels, Point, Stateful, StatefulInteractiveElement, Styled,
    Window, anchored, deferred, div, px,
};
use tako_protocol::note::Note;

use super::NotesPage;
use crate::labels::notes as labels;
use crate::parts::menu::menu_box;
use crate::theme::palette::Color;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const WIDTH: f32 = 220.;
const WINDOW_MARGIN: f32 = 8.;
const PRIORITY: usize = 200;

pub(super) struct RowMenu {
    note: Note,
    position: Point<Pixels>,
    focus: FocusHandle,
    focus_before: Option<FocusHandle>,
}

impl NotesPage {
    pub(super) fn open_the_row_menu(
        &mut self,
        note: Note,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<NotesPage>,
    ) {
        let focus = cx.focus_handle();
        let focus_before = window.focused(cx);
        focus.focus(window, cx);
        self.row_menu = Some(RowMenu {
            note,
            position,
            focus,
            focus_before,
        });
        cx.notify();
    }

    fn close_the_row_menu(
        &mut self,
        window: &mut Window,
        cx: &mut Context<NotesPage>,
    ) -> Option<Note> {
        let menu = self.row_menu.take()?;
        if let Some(before) = &menu.focus_before {
            before.focus(window, cx);
        }
        cx.notify();
        Some(menu.note)
    }

    pub(super) fn row_menu(&self, cx: &Context<NotesPage>) -> Option<AnyElement> {
        let open = self.row_menu.as_ref()?;
        let palette = cx.palette();
        let row = |id: &'static str, label: &'static str, color: Color| {
            menu_row(id, color, cx).child(label)
        };
        let menu = menu_box("note-menu", WIDTH, cx)
            .track_focus(&open.focus)
            .on_key_down(cx.listener(|page, event: &KeyDownEvent, window, cx| {
                match event.keystroke.key.as_str() {
                    "escape" => {
                        page.close_the_row_menu(window, cx);
                    }
                    "backspace" => page.delete_from_the_menu(window, cx),
                    _ => return,
                }
                cx.stop_propagation();
            }))
            .on_mouse_down_out(cx.listener(|page, _, window, cx| {
                page.close_the_row_menu(window, cx);
            }))
            .child(
                row("open-note", labels::OPEN, palette.text).on_click(cx.listener(
                    |page, _, window, cx| {
                        if let Some(note) = page.close_the_row_menu(window, cx) {
                            page.pick(note, window, cx);
                        }
                    },
                )),
            )
            .child(
                row("copy-note-path", labels::COPY_ITS_PATH, palette.text).on_click(cx.listener(
                    |page, _, window, cx| {
                        if let Some(note) = page.close_the_row_menu(window, cx) {
                            let path = note.path.display().to_string();
                            cx.write_to_clipboard(ClipboardItem::new_string(path));
                        }
                    },
                )),
            )
            .child(
                row("delete-note", labels::DELETE_NOTE, palette.error)
                    .child(
                        div()
                            .text_color(hsla(palette.muted))
                            .child(labels::DELETE_KEY),
                    )
                    .on_click(
                        cx.listener(|page, _, window, cx| page.delete_from_the_menu(window, cx)),
                    ),
            );
        let menu = anchored()
            .position(open.position)
            .anchor(Anchor::TopLeft)
            .snap_to_window_with_margin(px(WINDOW_MARGIN))
            .child(menu);
        Some(deferred(menu).with_priority(PRIORITY).into_any_element())
    }

    fn delete_from_the_menu(&mut self, window: &mut Window, cx: &mut Context<NotesPage>) {
        if let Some(note) = self.close_the_row_menu(window, cx) {
            self.delete(note.note, cx);
        }
    }
}

fn menu_row(id: &'static str, color: Color, cx: &gpui::App) -> Stateful<Div> {
    let hover = hsla(cx.palette().fill);
    div()
        .id(id)
        .debug_selector(move || id.to_string())
        .flex()
        .items_center()
        .justify_between()
        .px_2()
        .py(px(7.))
        .rounded(px(6.))
        .text_role(TextRole::Body, cx)
        .text_color(hsla(color))
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
}
