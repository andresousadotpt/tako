use gpui::{Context, Window};
use gpui_component::input::Enter;

use crate::editor::view::EditorView;

impl EditorView {
    pub(in crate::editor) fn move_in_the_names(&mut self, by: isize, cx: &mut Context<EditorView>) {
        if !self.names_show(cx) {
            return;
        }
        if let Some(open) = &mut self.language.completion.open {
            open.you_moved = true;
            open.rows.move_by(by);
            open.show_the_picked_row();
        }
        cx.stop_propagation();
        cx.notify();
    }

    pub(in crate::editor) fn enter_takes_a_name(
        &mut self,
        enter: &Enter,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        if Enter::is_primary(enter) {
            self.take_the_picked_name(window, cx);
        }
    }

    pub(in crate::editor) fn tab_takes_a_name(
        &mut self,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        self.take_the_picked_name(window, cx);
    }

    fn take_the_picked_name(&mut self, window: &mut Window, cx: &mut Context<EditorView>) {
        let picked = self.language.completion.open.as_ref();
        let picked = picked.map(|open| open.rows.picked());
        if let Some(picked) = picked.filter(|_| self.names_show(cx)) {
            self.take_the_name(picked, window, cx);
            cx.stop_propagation();
        }
    }

    pub(in crate::editor) fn escape_closes_the_names(&mut self, cx: &mut Context<EditorView>) {
        let shows_a_list = self.names_show(cx);
        if let Some(open) = &self.language.completion.open {
            self.language.completion.closed_in = Some((open.file.clone(), open.start));
            self.close_the_names(cx);
        }
        if shows_a_list {
            cx.stop_propagation();
        }
    }
}
