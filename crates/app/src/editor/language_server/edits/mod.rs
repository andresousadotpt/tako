mod fixes;
mod fixes_view;
mod format;
mod labels;
mod note;

use std::path::Path;

use editor_lsp_types::CompletionItem;
use gpui::{App, AppContext, Context, Task, Window};
use gpui_component::Rope;
use gpui_component::input::EditorState;
use tako_protocol::language_server::{
    CantEditReason, CantMakeEdit, EditAction, LanguageServerMakeEditsParams,
};
use tako_protocol::{CallError, code};

use self::fixes::FixMenu;
use self::note::EditNote;
use super::lookup::NoAnswer;
use crate::editor::disk_edits::DiskEdits;
use crate::editor::edit_sets::{DoesntFit, OneEdit, edits_of_one_file};
use crate::editor::keep_place::{Moved, change_and_keep_the_place};
use crate::editor::open_files::FileKey;
use crate::editor::view::EditorView;

#[derive(Default)]
pub struct Edits {
    menu: Option<FixMenu>,
    note: Option<EditNote>,
    making: Option<Task<()>>,
}

struct Made {
    edit: OneEdit,
    lines: usize,
    before: Rope,
    after: Rope,
    edits_seen: u64,
}

enum NotMade {
    TheTextChanged,
    Refused(Option<String>),
    NoAnswer,
}

impl From<NoAnswer> for NotMade {
    fn from(no_answer: NoAnswer) -> NotMade {
        let error = match no_answer {
            NoAnswer::TheTextChanged => return NotMade::TheTextChanged,
            NoAnswer::Failed(error) => error,
        };
        match error {
            CallError::Rpc(error) if error.code == code::INVALID_PARAMS => NotMade::TheTextChanged,
            CallError::Rpc(error) if error.code == code::CANT_MAKE_EDIT => {
                let data: Option<CantMakeEdit> = error.data_as();
                match data.map(|data| data.reason) {
                    Some(CantEditReason::Changed) => NotMade::TheTextChanged,
                    _ => NotMade::Refused(Some(error.message)),
                }
            }
            error => {
                tracing::info!(%error, "a language server made no edits");
                NotMade::NoAnswer
            }
        }
    }
}

impl From<DoesntFit> for NotMade {
    fn from(_: DoesntFit) -> NotMade {
        NotMade::Refused(None)
    }
}

impl Made {
    fn from_edit(edit: OneEdit, before: Rope, edits_seen: u64) -> Made {
        let after = edit.apply(&before);
        let lines = DiskEdits::between(&before.to_string(), &after.to_string());
        Made {
            edit,
            lines: lines.lines_that_differ(),
            before,
            after,
            edits_seen,
        }
    }
}

impl EditorView {
    fn make_edits(
        &mut self,
        path: &Path,
        action: EditAction,
        cx: &mut Context<EditorView>,
    ) -> Option<Task<Result<Option<Made>, NotMade>>> {
        let before = self
            .shown_file()
            .filter(|file| file.key.path == path)?
            .now(cx);
        let edits_seen = self.language.links.get(path)?.sync.edits_seen();
        let path = path.to_path_buf();
        let asked_in = path.clone();
        let asking = self.ask_or_say_why(
            &path,
            move |version, connection, cx| {
                let params = LanguageServerMakeEditsParams {
                    path: asked_in,
                    version,
                    action,
                };
                connection.make_edits(params, cx)
            },
            cx,
        )?;
        let path = path.clone();
        Some(cx.background_spawn(async move {
            let (version, set) = asking.await?;
            let edits = edits_of_one_file(set, &path, version)?;
            let edit = OneEdit::of(&edits, &before)?;
            Ok(edit.map(|edit| Made::from_edit(edit, before, edits_seen)))
        }))
    }

    fn apply(
        &mut self,
        file: &FileKey,
        made: &Made,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) -> Result<(), NotMade> {
        let is_the_same_text = self
            .shown_link()
            .is_some_and(|link| link.sync.edits_seen() == made.edits_seen);
        let can_change = self
            .shown_file()
            .is_some_and(|shown| shown.key == *file && !shown.is_read_only());
        if !can_change || self.compares_the_shown_file() || !is_the_same_text {
            return Err(NotMade::TheTextChanged);
        }
        let Made {
            edit,
            before,
            after,
            ..
        } = made;
        let moved_offset = |offset| edit.moved_offset(offset);
        let moved = Moved {
            offset: moved_offset,
            line: |line| edit.moved_line(line, before, after),
        };
        self.put_in_one_step(edit, &moved, window, cx);
        Ok(())
    }

    pub(super) fn put_in_one_step(
        &self,
        edit: &OneEdit,
        moved: &Moved<impl Fn(usize) -> usize, impl Fn(usize) -> usize>,
        window: &mut Window,
        cx: &mut Context<EditorView>,
    ) {
        let Some(text) = self.shown_file().map(|file| file.text.clone()) else {
            return;
        };
        let had_your_keys = window.focused(cx);
        let new = CompletionItem {
            label: edit.text.clone(),
            ..CompletionItem::default()
        };
        let put_in = |state: &mut EditorState, window: &mut Window, cx: &mut Context<_>| {
            state.insert_completion(&new, edit.replaced.clone(), window, cx);
        };
        change_and_keep_the_place(&text, moved, put_in, window, cx);
        if let Some(had_your_keys) = had_your_keys {
            had_your_keys.focus(window, cx);
        }
    }

    pub(super) fn leave_the_edits_after_you_typed(&mut self) {
        self.language.edits.note = None;
        self.language.edits.menu = None;
    }

    pub(super) fn leave_the_edits_you_moved_from(&mut self, cx: &App) {
        let shown = self.shown_file();
        let here = shown.map(|file| (file.key.clone(), file.text.read(cx).cursor()));
        let edits = &mut self.language.edits;
        let is_here = |file: &FileKey, caret: usize| {
            here.as_ref()
                .is_some_and(|here| (&here.0, here.1) == (file, caret))
        };
        edits.menu.take_if(|menu| !is_here(&menu.file, menu.caret));
        edits.note.take_if(|note| {
            let stays_at = note.stays_at;
            stays_at.is_some_and(|caret| !is_here(&note.file, caret))
        });
    }
}
