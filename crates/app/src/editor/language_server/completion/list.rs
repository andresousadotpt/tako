use gpui::{App, Context, Entity, Focusable, Window, px};
use gpui_component::Rope;
use gpui_component::input::EditorState;

use super::room::Room;
use super::rows::Word;
use crate::editor::view::EditorView;

fn shows_a_list(text: &Entity<EditorState>, cx: &App) -> bool {
    text.read(cx).completion_menu_state().open
}

impl EditorView {
    pub(super) fn typed_word(&self, cx: &App) -> Option<String> {
        let open = self.language.completion.open.as_ref()?;
        let text = self.files.get(&open.file)?.now(cx);
        Some(text.slice(open.start..open.caret).to_string())
    }

    pub(super) fn present_the_names(&mut self, cx: &mut Context<EditorView>) {
        let (Some(open), Some(typed)) = (&self.language.completion.open, self.typed_word(cx))
        else {
            return;
        };
        let Some(file) = self.files.get(&open.file) else {
            return;
        };
        let text: Rope = file.now(cx);
        let bounds = file
            .text
            .read(cx)
            .range_to_bounds(&(open.caret..open.caret));
        let caret = bounds.map_or(px(0.), |bounds| bounds.left());
        let room = Room::right_of(caret, self.language.completion.window_width, cx);
        let word = Word {
            text: &text,
            typed: &typed,
            grammar: file.language.grammar,
            room,
        };
        let items = open.rows.items(&word);
        let (state, start) = (file.text.clone(), open.start);
        state.update(cx, |state, cx| {
            state.lsp_mut().completion_menu.max_width = room.width;
            state.present_completion_items(start, typed, items, cx);
        });
    }

    pub(in crate::editor::language_server) fn names_show(&self, cx: &App) -> bool {
        let open = self.language.completion.open.as_ref();
        open.and_then(|open| self.files.get(&open.file))
            .is_some_and(|file| shows_a_list(&file.text, cx))
    }

    pub(in crate::editor::language_server) fn close_the_names(
        &mut self,
        cx: &mut Context<EditorView>,
    ) {
        let Some(open) = self.language.completion.open.take() else {
            return;
        };
        if let Some(file) = self.files.get(&open.file) {
            file.text
                .clone()
                .update(cx, |state, cx| state.dismiss_completion_overlay(cx));
        }
    }

    pub(in crate::editor::language_server) fn close_the_names_you_left(
        &mut self,
        cx: &mut Context<EditorView>,
    ) {
        let Some(open) = &self.language.completion.open else {
            return;
        };
        let is_at_your_caret = self
            .shown_file()
            .is_some_and(|file| file.key == open.file && file.text.read(cx).cursor() == open.caret);
        if !is_at_your_caret {
            self.close_the_names(cx);
        }
    }

    pub(in crate::editor) fn close_what_needs_your_caret(
        &mut self,
        window: &Window,
        cx: &mut Context<EditorView>,
    ) {
        self.language.completion.window_width = window.viewport_size().width;
        let has_your_caret = self
            .shown_file()
            .is_some_and(|file| file.text.focus_handle(cx).is_focused(window));
        if !has_your_caret {
            self.close_the_names(cx);
            self.language.reason = None;
            self.language.signature = None;
        }
    }

    #[cfg(test)]
    pub fn names_text(&self, cx: &App) -> Option<Vec<String>> {
        let file = self.shown_file().filter(|_| self.names_show(cx))?;
        let shown = file.text.read(cx).completion_menu_state();
        let rows = shown.items.iter().map(|item| {
            let detail = item.detail.iter().map(|detail| format!(" {detail}"));
            detail.fold(item.label.clone(), |row, detail| row + &detail)
        });
        Some(rows.collect())
    }

    #[cfg(test)]
    pub fn first_docs(&self, cx: &App) -> Option<String> {
        let file = self.shown_file()?;
        let shown = file.text.read(cx).completion_menu_state();
        match shown.items.first()?.documentation.as_ref()? {
            editor_lsp_types::Documentation::String(docs) => Some(docs.clone()),
            editor_lsp_types::Documentation::MarkupContent(docs) => Some(docs.value.clone()),
        }
    }
}
