use editor_lsp_types::CompletionItem;
use gpui::{App, Bounds, Context, Focusable, Pixels, Window};

use super::OpenWord;
use super::rows::Import;
use crate::editor::language_server::places::offset_of;
use crate::editor::view::EditorView;

impl EditorView {
    pub(super) fn typed_word(&self, cx: &App) -> Option<String> {
        let open = self.language.completion.open.as_ref()?;
        let text = self.files.get(&open.file)?.now(cx);
        Some(text.slice(open.start..open.caret).to_string())
    }

    pub(super) fn show_the_names(&mut self, cx: &mut Context<EditorView>) {
        let typed = self.typed_word(cx);
        if let (Some(open), Some(typed)) = (&mut self.language.completion.open, typed) {
            open.rows.narrow_to(&typed);
            open.show_the_picked_row();
            cx.notify();
        }
    }

    pub(super) fn names_and_their_word(&self, cx: &App) -> Option<(&OpenWord, Bounds<Pixels>)> {
        let open = self.language.completion.open.as_ref()?;
        let file = self.shown_file().filter(|file| file.key == open.file)?;
        let text = file.text.read(cx);
        let word = text.range_to_bounds(&(open.start..open.start))?;
        let is_on_screen = text.input_bounds().contains(&word.center());
        (is_on_screen && !open.rows.is_empty()).then_some((open, word))
    }

    pub(in crate::editor::language_server) fn names_show(&self, cx: &App) -> bool {
        self.names_and_their_word(cx).is_some()
    }

    pub(super) fn take_the_name(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        let typed = self.typed_word(cx).unwrap_or_default();
        let Some(open) = &self.language.completion.open else {
            return;
        };
        let (Some(file), Some(taken), Some(row)) = (
            self.files.get(&open.file),
            open.rows.take(index, &typed),
            open.rows.name_at(index),
        ) else {
            return;
        };
        let (state, text) = (file.text.clone(), file.now(cx));
        let file = open.file.clone();
        let open = self.language.completion.open.take();
        cx.notify();
        self.language.completion.takes_a_row = true;
        if self.take_with_its_import(&taken, window, cx) {
            return;
        }
        let span = taken.name.span;
        let replaced = offset_of(&text, span.start)..offset_of(&text, span.end);
        let name_ends_at = replaced.start + taken.name.text.len();
        let name = CompletionItem {
            label: taken.name.text,
            ..CompletionItem::default()
        };
        state.update(cx, |state, cx| {
            state.insert_completion(&name, replaced, window, cx);
        });
        if taken.import == Import::NotKnownYet {
            let reading_docs = open.and_then(|open| open._reading_docs);
            self.wait_for_its_import(file, row, name_ends_at, reading_docs, cx);
        }
    }

    pub(in crate::editor::language_server) fn close_the_names(
        &mut self,
        cx: &mut Context<EditorView>,
    ) {
        if self.language.completion.open.take().is_some() {
            cx.notify();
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
        let has_your_caret = self
            .shown_file()
            .is_some_and(|file| file.text.focus_handle(cx).is_focused(window));
        if !has_your_caret {
            self.close_the_fixes(cx);
            self.close_the_names(cx);
            self.language.reason = None;
            self.language.signature = None;
        }
    }

    #[cfg(test)]
    pub fn names_text(&self, cx: &App) -> Option<Vec<String>> {
        let (open, _) = self.names_and_their_word(cx)?;
        let rows = (0..open.rows.len()).filter_map(|index| open.rows.row(index));
        let text = rows.map(|row| {
            let detail = row.detail.iter().map(|detail| format!(" {detail}"));
            detail.fold(row.name.to_string(), |text, detail| text + &detail)
        });
        Some(text.collect())
    }

    #[cfg(test)]
    pub fn picked_name(&self, cx: &App) -> Option<String> {
        let (open, _) = self.names_and_their_word(cx)?;
        let row = open.rows.row(open.rows.picked())?;
        Some(row.name.to_string())
    }

    #[cfg(test)]
    pub fn picked_docs(&self, cx: &App) -> Option<String> {
        let (open, _) = self.names_and_their_word(cx)?;
        open.rows.docs_of_the_picked()?.docs.clone()
    }
}
