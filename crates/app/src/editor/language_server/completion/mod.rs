mod imports;
mod keys;
mod list;
mod opens;
mod place;
mod rows;
pub mod setting;
mod view;

use std::collections::HashMap;
use std::path::Path;

use gpui::{App, Context, ScrollStrategy, Task, UniformListScrollHandle, Window};
use tako_protocol::language_server::{
    CompletionAsked, CompletionRow, CompletionRowDocs, Language, LanguageServerCompleteParams,
    LanguageServerCompletionDocsParams,
};
use tako_protocol::name_match::word_before;

use self::imports::ImportToCome;
use self::opens::Typing;
use self::rows::{RowName, Rows};
use self::setting::CompletionSetting;
use super::change::{Change, line_before};
use super::labels;
use super::places::place_at;
use super::reason::{AskedFor, Reason, WhyNot};
use crate::editor::open_files::FileKey;
use crate::editor::view::EditorView;

#[derive(Default)]
pub struct Completion {
    open: Option<OpenWord>,
    closed_in: Option<(FileKey, usize)>,
    takes_a_row: bool,
    import_to_come: Option<ImportToCome>,
}

struct OpenWord {
    file: FileKey,
    start: usize,
    caret: usize,
    edits_seen: u64,
    asked: CompletionAsked,
    rows: Rows,
    scroll: UniformListScrollHandle,
    you_moved: bool,
    _asking: Task<()>,
    _reading_docs: Option<Task<()>>,
}

#[derive(Clone, PartialEq, Eq)]
struct AskedAt {
    file: FileKey,
    caret: usize,
    edits_seen: u64,
}

impl OpenWord {
    fn is_at(&self, asked: &AskedAt) -> bool {
        self.file == asked.file && self.caret == asked.caret && self.edits_seen == asked.edits_seen
    }

    fn show_the_picked_row(&self) {
        let picked = self.rows.picked();
        self.scroll.scroll_to_item(picked, ScrollStrategy::Nearest);
    }
}

impl EditorView {
    pub(super) fn complete_after_an_edit(
        &mut self,
        path: &Path,
        change: Change,
        cx: &mut Context<EditorView>,
    ) {
        let takes_a_row = std::mem::take(&mut self.language.completion.takes_a_row);
        let Some(file) = self.shown_file().filter(|file| file.key.path == path) else {
            return;
        };
        let (key, caret) = (file.key.clone(), file.text.read(cx).cursor());
        let text = file.now(cx);
        let before = line_before(&text, caret);
        let typing = Typing {
            change,
            before: &before,
            after: text.chars_at(caret).next(),
            language: Language::of(path),
        };
        let start = caret - word_before(&before).len();
        let word = (key, start);
        let is_open = self.language.completion.open.as_ref();
        let goes_on = is_open.is_some_and(|open| open.file == word.0 && open.start == start)
            && typing.stays_in_the_word();
        let as_you_type =
            self.connection.read(cx).completion_setting() == CompletionSetting::AsYouType;
        let you_closed_it = self.language.completion.closed_in.as_ref() == Some(&word);
        let opens = as_you_type
            && !you_closed_it
            && typing.opens_the_list()
            && !self.is_in_your_part(file, cx);
        if !you_closed_it {
            self.language.completion.closed_in = None;
        }
        if !takes_a_row && (goes_on || opens) && self.a_server_can_answer(cx) {
            self.ask_for_names(word, caret, CompletionAsked::Typing, cx);
        } else {
            self.close_the_names(cx);
        }
    }

    pub(in crate::editor) fn completion_is_off(&self, cx: &App) -> bool {
        self.connection.read(cx).completion_setting() == CompletionSetting::Off
    }

    pub(in crate::editor) fn show_completion(&mut self, cx: &mut Context<EditorView>) {
        if self.completion_is_off(cx) {
            return;
        }
        self.close_hover_card(cx);
        self.close_the_fixes(cx);
        self.language.reason = None;
        let Some(file) = self.shown_file() else {
            return;
        };
        let (key, caret) = (file.key.clone(), file.text.read(cx).cursor());
        let start = caret - word_before(&line_before(&file.now(cx), caret)).len();
        if self.a_server_can_answer(cx) {
            self.ask_for_names((key, start), caret, CompletionAsked::Key, cx);
        } else {
            self.say_why_not(WhyNot::NoServerAnswers, AskedFor::Completion, start, cx);
        }
    }

    fn ask_for_names(
        &mut self,
        (file, start): (FileKey, usize),
        caret: usize,
        asked: CompletionAsked,
        cx: &mut Context<EditorView>,
    ) {
        let Some(text) = self.files.get(&file).map(|file| file.now(cx)) else {
            return;
        };
        let Some(link) = self.language.links.get(&file.path) else {
            return;
        };
        let about = AskedAt {
            file: file.clone(),
            caret,
            edits_seen: link.sync.edits_seen(),
        };
        let (path, at) = (file.path.clone(), place_at(&text, caret));
        let asking = self.ask_about_the_text(
            &file.path,
            move |version, connection, cx| {
                let params = LanguageServerCompleteParams {
                    path,
                    version,
                    at,
                    asked,
                };
                connection.complete(params, cx)
            },
            cx,
        );
        let edits_seen = about.edits_seen;
        let asking = cx.spawn(async move |view, cx| {
            let found = match asking {
                Some(asking) => asking.await,
                None => None,
            };
            let rows = found
                .filter(|(version, found)| found.version == *version)
                .map(|(_, found)| found.rows);
            view.update(cx, |view, cx| view.found_names(&about, rows, cx))
                .ok();
        });
        let completion = &mut self.language.completion;
        let same_word = completion
            .open
            .take()
            .filter(|open| open.file == file && open.start == start);
        let (rows, reading_docs) = same_word
            .map(|open| (open.rows, open._reading_docs))
            .unwrap_or_default();
        completion.open = Some(OpenWord {
            file,
            start,
            caret,
            edits_seen,
            asked,
            rows,
            scroll: UniformListScrollHandle::new(),
            you_moved: false,
            _asking: asking,
            _reading_docs: reading_docs,
        });
        self.show_the_names(cx);
    }

    fn found_names(
        &mut self,
        about: &AskedAt,
        rows: Option<Vec<CompletionRow>>,
        cx: &mut Context<EditorView>,
    ) {
        let shows_a_list = self.names_show(cx);
        let Some(open) = &mut self.language.completion.open else {
            return;
        };
        if !open.is_at(about) || (open.you_moved && shows_a_list) {
            return;
        }
        let (start, you_asked) = (open.start, open.asked == CompletionAsked::Key);
        let Some(rows) = rows else {
            if you_asked {
                self.close_the_names(cx);
                self.say_why_not(WhyNot::NoAnswer, AskedFor::Completion, start, cx);
            }
            return;
        };
        if rows.is_empty() {
            self.close_the_names(cx);
            if you_asked {
                let reason = Reason::new(labels::NO_NAMES_FOUND, AskedFor::Completion);
                self.show_the_reason(reason, start, cx);
            }
            return;
        }
        let Some(typed) = self.typed_word(cx) else {
            return;
        };
        let Some(open) = &mut self.language.completion.open else {
            return;
        };
        open.rows.found(rows, &typed);
        if !you_asked && open.rows.change_nothing(&typed) {
            self.close_the_names(cx);
            return;
        }
        open.show_the_picked_row();
        cx.notify();
        self.read_the_docs(about.clone(), cx);
    }

    fn read_the_docs(&mut self, about: AskedAt, cx: &mut Context<EditorView>) {
        let open = self.language.completion.open.as_ref();
        let Some(open) = open.filter(|open| open.rows.need_docs()) else {
            return;
        };
        let (names, start) = (open.rows.names(), open.start);
        let path = about.file.path.clone();
        let asking = self.ask_about_the_text(
            &about.file.path,
            move |version, connection, cx| {
                let params = LanguageServerCompletionDocsParams { path, version };
                connection.completion_docs(params, cx)
            },
            cx,
        );
        let Some(asking) = asking else {
            return;
        };
        let (word, window) = ((about.file, start), self.window);
        let reading = cx.spawn(async move |view, cx| {
            let found = asking.await;
            let Some((_, found)) = found.filter(|(version, found)| found.version == *version)
            else {
                return;
            };
            window
                .update(cx, |_, window, cx| {
                    view.update(cx, |view, cx| {
                        let docs = names.into_iter().zip(found.rows).collect();
                        view.learned_docs(&word, docs, window, cx);
                    })
                })
                .ok();
        });
        if let Some(open) = &mut self.language.completion.open {
            open._reading_docs = Some(reading);
        }
    }
    fn learned_docs(
        &mut self,
        (file, start): &(FileKey, usize),
        docs: HashMap<RowName, CompletionRowDocs>,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        self.add_the_import(file, &docs, window, cx);
        let open = self.language.completion.open.as_mut();
        if let Some(open) = open.filter(|open| open.file == *file && open.start == *start) {
            open.rows.learned(docs);
            cx.notify();
        }
    }
}
