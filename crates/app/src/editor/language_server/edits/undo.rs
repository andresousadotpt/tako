use std::path::Path;

use gpui::{Action, App, Context, Focusable, Window};
use gpui_component::Rope;
use gpui_component::input::{Redo, Undo};

use super::changing_files::{Change, Direction, NotChanged, change_files};
use super::labels;
use crate::editor::edit_sets::changes::FileChange;
use crate::editor::language_server::status::{Act, ServerNote};
use crate::editor::open_files::{FileKey, shown_path};
use crate::editor::view::EditorView;
use crate::parts::status_line::StatusTone;

const PAST_BOTH_HALVES: usize = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetKind {
    Rename,
    Fix,
}

#[derive(Default)]
pub struct AppliedSets {
    newest_last: Vec<AppliedSet>,
    is_changing: bool,
    is_stepping_over: bool,
}

struct AppliedSet {
    asked_in: FileKey,
    kind: SetKind,
    files: Vec<FileChange>,
    is_undone: bool,
}

impl AppliedSet {
    fn is_in_the_session_of(&self, file: &FileKey) -> bool {
        self.asked_in.session == file.session
    }

    fn left(&self, file: &FileKey, text: &Rope) -> bool {
        let left_it =
            |change: &FileChange| change.path.as_ref() == Some(&file.path) && change.after == *text;
        self.is_in_the_session_of(file) && self.files.iter().any(left_it)
    }
}

impl AppliedSets {
    fn that_left(&self, file: &FileKey, text: &Rope) -> Option<usize> {
        let sets = &self.newest_last;
        sets.iter()
            .rposition(|set| !set.is_undone && set.left(file, text))
    }

    fn newest(&self, kind: SetKind, file: &FileKey) -> Option<usize> {
        self.newest_last
            .iter()
            .rposition(|set| !set.is_undone && set.kind == kind && set.is_in_the_session_of(file))
    }

    fn is_half_of_an_undone_set(&self, file: &FileKey, text: &Rope) -> bool {
        let sets = &self.newest_last;
        sets.iter().any(|set| set.is_undone && set.left(file, text))
            && self.that_left(file, text).is_none()
    }

    fn changed(&self, file: &FileKey) -> bool {
        let sets = self.newest_last.iter().filter(|set| set.is_undone);
        let mut files = sets.flat_map(|set| &set.files);
        files.any(|change| change.path.as_ref() == Some(&file.path))
    }
}

impl EditorView {
    pub(super) fn remember_the_set(
        &mut self,
        asked_in: &FileKey,
        kind: SetKind,
        files: Vec<FileChange>,
    ) {
        self.language.edits.applied.newest_last.push(AppliedSet {
            asked_in: asked_in.clone(),
            kind,
            files,
            is_undone: false,
        });
    }

    pub(super) fn say_what_it_changed(&mut self, file: &FileKey, cx: &mut Context<EditorView>) {
        let newest = self.language.edits.applied.newest_last.last();
        if let Some(set) = newest.filter(|set| set.asked_in == *file) {
            let files = set.files.len();
            let (text, undo) = match set.kind {
                SetKind::Rename => (labels::renamed_in_files(files), Act::UndoRename),
                SetKind::Fix => (labels::changed_files(files), Act::UndoRefactoring),
            };
            let says = ServerNote {
                act: Some(undo),
                ..ServerNote::plain(text)
            };
            self.say_until_you_move(file, says, cx);
        }
    }

    pub(in crate::editor) fn can_undo_a_rename(&self) -> bool {
        let applied = &self.language.edits.applied;
        let file = self.shown_file().map(|file| &file.key);
        file.is_some_and(|file| applied.newest(SetKind::Rename, file).is_some())
    }

    pub(in crate::editor) fn undo_the_rename(
        &mut self,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        self.undo_the_newest(SetKind::Rename, window, cx);
    }

    pub(in crate::editor) fn undo_the_refactoring(
        &mut self,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        self.undo_the_newest(SetKind::Fix, window, cx);
    }

    fn undo_the_newest(
        &mut self,
        kind: SetKind,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        let applied = &self.language.edits.applied;
        let file = self.shown_file().map(|file| &file.key);
        if let Some(set) = file.and_then(|file| applied.newest(kind, file)) {
            self.undo_the_set(set, window, cx);
        }
    }

    pub(in crate::editor) fn undo_takes_back_the_whole_set(
        &mut self,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        let Some((file, text)) = self.text_with_your_keys(window, cx) else {
            return;
        };
        match self.language.edits.applied.that_left(&file, &text) {
            Some(set) => {
                cx.stop_propagation();
                self.undo_the_set(set, window, cx);
            }
            None => self.step_over_half_a_set(&file, Undo, window, cx),
        }
    }

    pub(in crate::editor) fn redo_brings_back_no_half_set(
        &mut self,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        if let Some((file, _)) = self.text_with_your_keys(window, cx) {
            self.step_over_half_a_set(&file, Redo, window, cx);
        }
    }

    fn text_with_your_keys(&self, window: &Window, cx: &App) -> Option<(FileKey, Rope)> {
        let file = self.shown_file()?;
        let has_your_keys = file.text.focus_handle(cx).is_focused(window);
        let is_stepping_over = self.language.edits.applied.is_stepping_over;
        (has_your_keys && !is_stepping_over).then(|| (file.key.clone(), file.now(cx)))
    }

    fn step_over_half_a_set<A: Action>(
        &self,
        file: &FileKey,
        step: A,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        if !self.language.edits.applied.changed(file) {
            return;
        }
        let (view, file) = (cx.weak_entity(), file.clone());
        window.defer(cx, move |window, cx| {
            let started = view.update(cx, |view, cx| {
                let shown = view.shown_file().filter(|shown| shown.key == file)?;
                let (text, now) = (shown.text.clone(), shown.now(cx));
                let applied = &mut view.language.edits.applied;
                let is_half = applied.is_half_of_an_undone_set(&file, &now);
                applied.is_stepping_over = is_half;
                is_half.then_some(text)
            });
            let Ok(Some(text)) = started else {
                return;
            };
            for _ in 0..PAST_BOTH_HALVES {
                let keys = text.focus_handle(cx);
                keys.dispatch_action(&step, window, cx);
            }
            let finished = view.update(cx, |view, _| {
                view.language.edits.applied.is_stepping_over = false;
            });
            finished.ok();
        });
    }

    fn undo_the_set(&mut self, index: usize, window: &mut Window, cx: &mut Context<EditorView>) {
        let applied = &mut self.language.edits.applied;
        let set = applied.newest_last.get(index);
        let Some(set) = set.filter(|_| !applied.is_changing) else {
            return;
        };
        let (asked_in, kind) = (set.asked_in.clone(), set.kind);
        let files = set.files.iter().rev().cloned().map(FileChange::back);
        let change = Change {
            files: files.collect(),
            asked_in,
            direction: Direction::Undo,
        };
        applied.is_changing = true;
        let says_so_in = self.shown_file().map(|file| file.key.clone());
        cx.spawn_in(window, async move |view, cx| {
            let undone = change_files(&view, change, cx).await;
            view.update(cx, |view, cx| {
                let applied = &mut view.language.edits.applied;
                applied.is_changing = false;
                match undone {
                    Ok(_) => {
                        applied.newest_last[index].is_undone = true;
                        view.language.edits.note = None;
                        cx.notify();
                    }
                    Err(why) => view.say_why_it_cant_undo(says_so_in, kind, &why, cx),
                }
            })
            .ok();
        })
        .detach();
    }

    fn say_why_it_cant_undo(
        &mut self,
        file: Option<FileKey>,
        kind: SetKind,
        why: &NotChanged,
        cx: &mut Context<EditorView>,
    ) {
        let Some(file) = file else {
            return;
        };
        let text = match why {
            NotChanged::TextChanged(path) => {
                labels::cant_undo(kind, &self.path_in_its_folder(&file, path, cx))
            }
            NotChanged::Stopped(stopped) => labels::cant_change_in_one_line(stopped),
            NotChanged::AnArmWorks | NotChanged::TheEditorIsGone => return,
        };
        let says = ServerNote::plain(text).toned(StatusTone::Bad);
        self.say_until_you_move(&file, says, cx);
    }

    fn path_in_its_folder(&self, file: &FileKey, path: &Path, cx: &App) -> String {
        let place = self.folders(&file.session, cx).place_of(path);
        shown_path(place.as_ref(), path).to_string()
    }
}
