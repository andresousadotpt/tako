use std::collections::HashMap;

use gpui::{Context, Task, Window};
use gpui_component::Rope;
use tako_protocol::language_server::{CompletionRowDocs, SpanEdit};

use super::rows::{Import, RowName, Taken};
use crate::editor::edit_sets::OneEdit;
use crate::editor::keep_place::Moved;
use crate::editor::language_server::edits::put_in_one_step;
use crate::editor::language_server::places::offset_of;
use crate::editor::open_files::FileKey;
use crate::editor::view::EditorView;

pub struct ImportToCome {
    file: FileKey,
    row: RowName,
    up_to_the_name: Rope,
    _reading_docs: Option<Task<()>>,
}

impl EditorView {
    pub(super) fn take_with_its_import(
        &mut self,
        taken: &Taken,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) -> bool {
        let Import::Known(import) = &taken.import else {
            return false;
        };
        let Some(text) = self.shown_file().map(|file| file.now(cx)) else {
            return false;
        };
        let edits: Vec<SpanEdit> = import.iter().chain([&taken.name]).cloned().collect();
        let Ok(Some(edit)) = OneEdit::of(&edits, &text) else {
            return false;
        };
        let name_ends_at = edit.moved_offset(offset_of(&text, taken.name.span.end));
        self.put_in(&edit, &text, move |_| name_ends_at, window, cx);
        true
    }

    fn put_in(
        &self,
        edit: &OneEdit,
        before: &Rope,
        offset: impl Fn(usize) -> usize,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        let after = edit.apply(before);
        let moved = Moved {
            offset,
            line: |line| edit.moved_line(line, before, &after),
        };
        if let Some(file) = self.shown_file() {
            put_in_one_step(&file.text, edit, &moved, window, cx);
        }
    }

    pub(super) fn wait_for_its_import(
        &mut self,
        file: FileKey,
        row: RowName,
        name_ends_at: usize,
        reading_docs: Option<Task<()>>,
        cx: &mut Context<EditorView>,
    ) {
        let text = self.files.get(&file).map(|file| file.now(cx));
        self.language.completion.import_to_come = text.map(|text| ImportToCome {
            file,
            row,
            up_to_the_name: text.slice(..name_ends_at).into(),
            _reading_docs: reading_docs,
        });
    }

    pub(super) fn add_the_import(
        &mut self,
        file: &FileKey,
        docs: &HashMap<RowName, CompletionRowDocs>,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        let completion = &mut self.language.completion;
        let Some(coming) = completion
            .import_to_come
            .take_if(|coming| coming.file == *file)
        else {
            return;
        };
        let import = docs.get(&coming.row).map(|docs| docs.import.as_slice());
        let (Some(import), Some(text)) = (import, self.text_with(&coming, cx)) else {
            return;
        };
        let word = &coming.up_to_the_name;
        let is_before_the_name = |edit: &SpanEdit| offset_of(&text, edit.span.end) < word.len();
        if !import.iter().all(is_before_the_name) {
            return;
        }
        if let Ok(Some(edit)) = OneEdit::of(import, &text) {
            self.put_in(&edit, &text, |offset| edit.moved_offset(offset), window, cx);
        }
    }

    fn text_with(&self, coming: &ImportToCome, cx: &Context<EditorView>) -> Option<Rope> {
        let text = self
            .shown_file()
            .filter(|shown| shown.key == coming.file)?
            .now(cx);
        let name_ends_at = coming.up_to_the_name.len();
        let still_has_it =
            text.len() >= name_ends_at && text.slice(..name_ends_at) == coming.up_to_the_name;
        still_has_it.then_some(text)
    }
}
