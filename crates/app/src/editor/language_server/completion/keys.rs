use gpui::{App, Context, Window};
use gpui_component::input::Enter;

use crate::editor::view::EditorView;

impl EditorView {
    pub(in crate::editor) fn you_moved_in_the_names(&mut self, cx: &App) {
        if self.names_show(cx)
            && let Some(open) = &mut self.language.completion.open
        {
            open.you_moved = true;
        }
    }

    pub(in crate::editor) fn enter_takes_a_name(&mut self, cx: &App) {
        self.language.completion.takes_a_row = self.names_show(cx);
    }

    pub(in crate::editor) fn tab_takes_a_name(
        &mut self,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        let text = self.shown_file().map(|file| file.text.clone());
        let Some(text) = text.filter(|_| self.names_show(cx)) else {
            return;
        };
        self.language.completion.takes_a_row = true;
        let enter = Enter {
            secondary: false,
            shift: false,
        };
        text.update(cx, |state, cx| {
            state.route_overlay_action(Box::new(enter), window, cx)
        });
        cx.stop_propagation();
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
